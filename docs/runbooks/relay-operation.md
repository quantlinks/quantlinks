# Runbook: relay operation

Operate a `HeadlessRelay` or `Appliance` node serving peers and forwarding
traffic without a user identity.

## Preconditions

- A signed release archive whose manifest verifies with
  `net-release verify --signed ... --trust-root ... --artifact ...`.
- systemd unit installed from `packaging/systemd/quantlinks-netd.service`
  with `CapabilityBoundingSet=CAP_NET_ADMIN` and
  `AmbientCapabilities=CAP_NET_ADMIN` only, or the Windows SCM installer with
  the architecture-matched `wintun.dll`, or the macOS LaunchDaemon registered
  through `SMAppService`.
- User-only local session credential file written by `netd` (mode `0600`).

## Procedure

1. Check `netd --doctor` (or `netctl doctor`) before opening for traffic.
2. Start the service with the role explicitly set:
   `netd --headless --role headless-relay --state-dir /var/lib/quantlinks`.
3. Verify local management health: `netctl status --json` and
   `netctl config explain --json` (provenance chain complete).
4. Confirm policy and patch apply plan before any routing or resolver changes:
   `netctl config plan ... --json`; apply requires `--confirm`/`--yes`.
5. Watch `netctl logs --follow --max-lines 200` and the `Diagnostics` qlog
   view; local web admin is disabled unless started with `--web` and a
   distinct loopback port and launch token.
6. On field E0 nodes confirm `field-relay` role: no TUN, plugin, or site
   surface; parcel/airtime policy only.

## Recovery

If the daemon exits unexpectedly, inspect `network-journal.json` and run
`netctl doctor --repair --confirm`. Follow the orphaned-route recovery runbook
if host routes or resolver state remain stale.
