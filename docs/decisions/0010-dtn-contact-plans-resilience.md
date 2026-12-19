# 0010 — DTN contact plans, custody routing, deep-space authority, and link resilience

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

> Naming note: ADR 0014 records that the E0 fountain codec is a documented
> non-interoperable profile, not RFC 6330 RaptorQ. Historical "RaptorQ"
> wording in this record is retained.

## Context

The delay-tolerant layer provides `net-dtn` (signed contact plans, BPv7/LTP-informed bundles and
custody, earliest-delivery routing, deep-space invariants, partition authority,
and virtual-time contact simulation) and `net-resilience` (SNR/BER link
adaptation, FEC/erasure preferences, NACK-only ARQ, make-before-break path
queueing, and best-effort/contact-aware/deep-space mode policies).

## Decision

- Contact plans are versioned, ML-DSA-87 signed, and carry explicit
  `PlanProvenance`; contacts carry peer DID, TAI start/end, uplink/downlink
  rates, delay, jitter, cost, reliability, and guard time. Strict canonical
  encoding/decoding, signature/version validation, observed-contact
  reconciliation, and a DSN/LunaNet JSON import adapter are provided.
- Time scales keep plans in TAI with injected TAI-UTC offsets for UTC display
  and mission-clock conversion; no ambient clock reads exist.
- Bundles carry id, source/destination, creation/expiry, priority, custody
  flag, sequence, and payload. Custody receipts explicitly record
  `relay_custody_not_trust = true`; earliest-delivery routing selects the
  earliest feasible guarded contact before expiry.
- Deep-space reference invariants are encoded in `DeepSpaceProfile` (2.56 s
  RTT, 1–10 Mbps down, 256 kbps–1 Mbps up, 8–12 h contact/day, 14-day
  blackout, 1e-3 BER). Partition authority combines leases with clock-skew
  confidence, offline revocation epoch bundles, and a large replay window.
- The virtual-time DTN simulator applies contact schedules, blackout clipping,
  deterministic BER/reliability corruption, lease checks, and delivery/
  non-expiry semantics; tests cover a 14-day blackout with clock skew.
- `net-resilience` adapts spreading factor/bandwidth/coding rate/frame size/
  TX power from SNR/BER with policy hooks, prefers LDPC/RaptorQ over
  retransmission, uses NACK-only ARQ and duplicated control frames on contact/
  deep-space paths, and queues frames make-before-break. Contact-aware and
  deep-space policies disable keepalive and RTT-bound timers by construction
  (property tested).
- The `net-constrained` fountain codec was upgraded to GF(256) Cauchy MDS
  parity so erasure-coded transfers complete from any sufficient subset of
  surviving contact symbols; `net-resilience` consumes it across simulated
  failed contacts.

## Consequences

- Contact-plan and bundle metadata decoders are fuzzed; contact plan
  signature/version/provenance tests and blackout/BER/lease simulator tests
  run in CI.
- No keepalive or timer-based failure is permitted inside contact windows for
  contact-aware/deep-space modes.
- Radio hardware drivers live in `net-air-iface`; media behavior under latency
  lives in `net-media`.
