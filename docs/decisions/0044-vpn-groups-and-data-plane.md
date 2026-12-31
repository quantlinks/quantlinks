# 0044 — Signed VPN groups and the daemon tunnel data plane

- **Status:** accepted
- **Date:** 2026-12-30
- **Deciders:** maintainers / owner

## Context

VPN membership was renderer-local JSON. There was no verifiable history for
owner, administrator, member, connection-grant, policy, or ownership changes,
and no daemon tunnel bound to those grants and epochs.

## Decision

`crates/net-vpn/src/group/` is a sans-io group state machine. Every change is
an ML-DSA-87 signed, domain-separated, hash-chained event; the network id is
derived from the genesis event. Owners appoint administrators, transfer
ownership, and delete; administrators manage members, grants, services,
disconnects, and policy; no role carries implicit connection access. Joins,
ownership transfers, and redirecting policies require the affected member's
signed acceptance. Concurrent branches are ordered deterministically (owner
events first, then revocations, then digest) and authors re-propose valid
losing events.

Members exchange heads and bounded event batches over the workflow channel on
link-up and after every change. The daemon tunnel carries IPv6 packets over
sealed mesh datagrams with per-session keys bound to network, peer, epoch, and
fresh nonces; every packet is checked against grants, epoch, and source and
destination addresses, and overlay addresses are stable per member. The
unprivileged daemon reaches TUN through the minimal privileged helper in
`crates/net-vpn/src/helper/`, which opens one device per authorized local
user, assigns the overlay address, installs validated routes, and relays
bounded packets. `PlatformTun` reads are non-blocking.

## Consequences

### Positive

- Membership and grants can be audited and converge after disconnects or forks.
- Epoch changes close stale sessions and still-authorized members reconnect.
- The daemon keeps no TUN/CAP_NET_ADMIN privilege at runtime.

### Negative / costs

- VPN traffic requires a direct UDP mesh link; there is no relay fallback.
- Release builds keep the feature behind the VPN platform gate.

### Follow-ups

- Record packaged-build TUN evidence per OS before opening the gate.
