# 0011 — Cross-platform VPN, prefix UCANs, kill switch, and split-DNS resolver

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The VPN and resolver layers provide `net-vpn` (approved platform crate for Layer 3 TUN, RFC 9221 QUIC
datagram VPN transport, prefix UCAN authorization, kill switch, route
isolation, state journal interface, and leak diagnostics) and `net-resolver`
(split-DNS local zones, per-tunnel scoped resolvers/search domains, explicit
DoQ upstreams, cache restrictions, and resolv.conf ownership).

## Decision

- `net-vpn` keeps `#![forbid(unsafe_op_in_unsafe_fn)]` and documents every
  unsafe TUN syscall block with a `SAFETY` comment; ast-grep allows unsafe only
  in approved platform crates (`net-vpn` included). Platform capability
  reporting is honest about split-tunneling tiers/availability, macOS utun
  4-byte header handling, Linux privilege requirements, and Wintun feature
  status. Privileged TUN tests are ignored unless privileges/hardware exist.
- VPN transport models RFC 9221 unreliable QUIC datagrams over authenticated
  sessions, enforces the E1+ `TunWorkload` cutoff (E0 TUN rejected), requires
  the `VpnDatagrams` ALPN plane and ML-DSA-87 raw public-key auth, clamps MTU
  to 1400, exposes BBR/pacing hooks, and selects Profile B mesh fallback behind
  symmetric CGNAT.
- Addressing supports self-certifying `0200::/7` IPv6 addresses derived from
  public keys and DN42-style segmented allocations. Prefix ownership is
  verified locally from pq-ucan delegation chains to a group root using
  `vpn/forward` capabilities; short-lived revocation lists flow through a
  gossip interface and revoked/expired chains are rejected.
- The kill switch is default-on and bound to firewall state/tunnel liveness;
  route isolation rejects default-route overrides and non-overlay routes; a
  state journal interface supports daemon crash reconciliation; the leak probe
  reports kill-switch/route-isolation/resolver-scoping diagnostics.
- `net-resolver` provides local per-peer zones, per-tunnel scoped resolvers and
  search domains, explicit DoQ upstreams, and no host-DNS fallback path.
  Resolver traffic on E0 air is rejected; cache population is allowed only at
  ceremony/E1+. `ResolvConfManager` owns `/etc/resolv.conf` or platform
  equivalent through a sandboxed backend with restore/repair hooks.

## Consequences

- Prefix UCAN authorization/revocation, kill switch/leak probe, and resolver
  scoping tests run on all three OSes; privileged TUN/netns integration tests
  are ignored and skip cleanly in CI.
- GUI controls and system-service installation are provided by the desktop/UI
  and packaging layers.
