# 0007 — Profile C garlic tunnels, guard isolation, and F2F darknet

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

Profile C privacy routing adds a privacy layer on top of `net-overlay`. It needs
unidirectional 3-hop tunnels with garlic bundling and session multiplexing,
guard isolation and randomized build-delay hooks, F2F allowlist mode, and
anonymous-session contracts. Threat-model residual risks must be
explicit rather than silently promising properties.

## Decision

- Model Profile C as unidirectional 3-hop tunnels with a sans-io ordered
  build/teardown state machine, garlic bundle/cell strict framing, and session
  multiplexing; expose latency policy/telemetry without an SLA.
- Keep long-lived guards in a `GuardSet` separate from public floodfills;
  `GuardAllocator` never reuses a guard across isolated anonymous sessions and
  supports Sybil/eclipse selection hooks (`SubnetDiversityHook`).
- Provide injectable `RandomSource`/`RandomizedBuildDelay` for deterministic
  randomized tunnel-build delays.
- Restrict F2F mode to trusted DID allowlisted peers and verify signed peer
  bindings before authorization.
- Enforce Profile C contracts: E2-only anonymous sessions, 0-RTT disabled, DHT
  persistence disabled, no metadata-leaking announce/fallback (targeted DHT,
  LAN, flat flood all rejected). Profile C plans expose `dht_persistence =
  false`.
- Document global passive adversary correlation, no cover-traffic claim,
  guard/Sybil residual risks, and latency non-guarantees in
  `docs/threat-model.md`.

## Consequences

- Profile C tunnel cell/frame parsing is fuzzed; tunnel state ordering has
  deterministic property checks; tunnel simulation tests unidirectional traffic
  and dropped-hop behavior without panics.
- No latency/throughput or cover-traffic guarantees are made; operational guard
  diversity and deployment trust remain future work.
- Profile D constrained parcel routing is handled by the constrained parcel
  layer.
