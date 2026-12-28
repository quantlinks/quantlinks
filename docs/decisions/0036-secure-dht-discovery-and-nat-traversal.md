# 0036 — Secure DHT discovery and NAT traversal

- **Status:** proposed
- **Date:** 2026-12-27
- **Deciders:** maintainers / owner

## Context

The repository already contains DHT record and routing primitives in
`net-overlay`: XOR-distance k-buckets, ML-DSA-87 signed mutable records with
strict monotonic sequence numbers, content-addressed immutable records,
namespaced mutable records, E2+ envelope cutoffs, and a bounded
`OverlayDriver` packet codec. Those types are sans-io and are not connected to
a daemon transport loop or a self-hostable DHT service.

Fast-path rendezvous in `net-fastpath` and `node-daemon` is bounded and
validated, but still operator-coordinated: an encoded offer/answer must be
carried between peers, the probe is a plaintext single-socket UDP exchange, and
`RelayAllocated` has no live producer outside tests. There is no automated WAN
peer discovery, no same-socket NAT hole punching, and no live relay forwarding
allocation.

ADR 0033 recorded the low-risk hardening of the existing flow and rejected
several tempting but unsafe additions. It also deferred same-socket punching
until authenticated exchange-bound candidates and an address policy exist. The
[comparison matrix](../comparison.md) currently overstates NAT traversal as a
finished built-in capability; that public wording is corrected separately from
the implementation work below.

## Decision

Build secure peer discovery and NAT traversal in ordered, default-off stages,
with each stage independently reviewable and guarded by abuse-case tests:

1. **Authenticated rendezvous and live relay path.** Carry candidates only over
   an authenticated, session-bound channel (an established QUIC/mesh session or
   an ephemeral transcript MAC binding both identities, nonce, expiry, and
   freshness). Add live relay allocation/forwarding to the self-hostable relay
   role: ML-DSA-87 authenticated relay identity, signed short-lived
   session-bound allocation tokens, per-identity/endpoint quotas, bounded
   buffers, and forwarding only between the two allocated endpoints. Relay
   selection comes only from local operator configuration or identity-pinned
   trusted relays, never from peers. A configured, identity-pinned relay or
   rendezvous server may report the requester's own observed source address
   only; arbitrary observed-address reports from peers are not accepted. Retire
   the plaintext `QFPR` echo probe.
2. **Same-socket QUIC hole punching.** Add a sans-io punch/path-validation state
   machine and live adapter that share one UDP socket between signaling,
   probing, and the resulting QUIC connection. Candidates must arrive through
   the authenticated exchange above and pass the existing candidate address
   policy. Probing uses QUIC Initial/path validation rather than a custom echo
   responder, with hard caps on candidate count, retries, padded bytes, and
   duration. Fallback to a relay requires explicit authenticated policy, never
   unauthenticated loss or ICMP signals.
3. **Private DHT discovery over authenticated transport.** Connect the
   `net-overlay` DHT to a live, identity-pinned QUIC transport and a real
   self-hostable bootstrap/DHT role. Iterative lookups are hop/fanout/time/byte
   bounded, records are verified before caching, negative results are
   untrusted, and DHT nodes remain untrusted availability infrastructure.
   Publication is opt-in per contact and short-lived: the DHT stores an opaque
   mailbox value encrypted end-to-end to the contact's identity key, never a
   plaintext address or presence record. Lookup keys are domain-separated and
   not enumerable; there is no searchable user directory. DHT persistence and
   lookup stay disabled for Profile C, F2F darknet, and below E2.
4. **Daemon, API, CLI, and evidence.** Wire the chosen flow behind default-off
   configuration, minimal local API/`netctl`/Diagnostics surfaces, and complete
   feature-coverage evidence. Keep diagnostics free of peer addresses and
   identities and update docs, threat model, limits, and the comparison matrix
   only with tested behavior.

### Security invariants

- No unauthenticated peer-facing message, responder, probe oracle, or open
  relay; Suite v1 PQ cryptography only with no classical fallback.
- No plaintext public/observed address publication in DHT records or long-term
  signed bindings; no arbitrary third-party target queries.
- Untrusted DHT nodes, relays, peers, and bootstrap endpoints: only signatures,
  key binding, expiry, monotonic sequence numbers, and address policy establish
  trust.
- Bounded decode and bounded state before allocation; reuse vetted
  `net-crypto`, `net-transport-proto`, and `net-transport-io` primitives; no
  `unsafe` outside the approved platform crate and no new dependency without
  `deny.toml`/OSV review.
- Every rejected design in ADR 0033 stays rejected, including STUN-like open
  responders, peer-supplied relay selection, always-warm relay/multipath,
  automatic relay demotion on loss/ICMP, probing unauthenticated candidates,
  and peer-reported NAT-type policy changes.

### Envelope support matrix

| Envelope / profile | Discovery and traversal support |
| --- | --- |
| E2 Broadband, E3 Fiber | Full staged flow: private DHT discovery, authenticated rendezvous, same-socket QUIC hole punching, relay fallback |
| E1 Narrowband | Existing LAN multicast/IBSS, configured peers, mesh links, and relay/mesh paths; no DHT and no automated WAN hole punching |
| E0 Constrained | Parcel store-and-forward, DODAG/Trickle, DTN custody/contact windows, radio mesh; no QUIC, DHT, or hole punching |
| Profile C Garlic | E2 only; DHT persistence/announce and relay fallback stay disabled |
| F2F darknet | Allowlisted peers only; no broad discovery |

Every new entry point uses the existing `ensure_dht_envelope` and
`plan_rendezvous` guards and fails closed with an explicit
"unavailable on this envelope/profile" result below E2 and for disabled
profiles.

### Verification requirements

- Fuzz targets plus crate `tests/fuzz_smoke.rs` coverage for every new wire
  format, record/mailbox decode, and relay/rendezvous frame.
- Bolero property tests and Kani harnesses where pure codecs and bounds apply;
  deterministic sans-io simulation for routing-table churn, eclipse/Sybil
  behavior, expiry, replay, and rate limits.
- Privileged Linux netns tests for NAT variants, direct confirmation, and
  relay-only fallback, plus soak tests for socket/state cleanup.
- Explicit abuse tests for reflection/amplification, SSRF/internal scanning,
  replay, rollback, cross-session substitution, unauthenticated relay use, and
  refusing unauthenticated or below-E2 entry points.
- Feature-coverage matrix updates, docs/link/locale gates, threat-model sync,
  and an internal code-audit pass before enabling by default.

## Consequences

### Positive

- WAN P2P becomes available by identity on E2/E3 without introducing an open
  reflector, plaintext address directory, or trusted DHT/relay assumption.
- The existing relay, DHT, and fast-path crates gain bounded live users instead
  of remaining library-only or manually coordinated.
- Envelope and privacy profiles keep explicit, tested refusal behavior.

### Negative / costs

- DHT lookup patterns remain visible to DHT nodes; relay endpoints remain
  visible to the relay. Self-hosted/private bootstrap and allowlisting remain
  operator choices.
- ML-DSA-87 verification and QUIC handshakes require connection and request
  rate limits to resist CPU exhaustion.
- The flow is opt-in and E2/E3-only; E0/E1 continue to rely on existing
  envelope-appropriate routing.

### Follow-ups

- Update the comparison matrix, capabilities, limits, and threat-model residual
  risks as each stage ships with test evidence.
- Keep ADR 0033 unchanged; this record extends its deferred items rather than
  rewriting it.

## Alternatives considered

- **Adopt a hyperdht-style DHT with signed public address records:** rejected;
  it reintroduces plaintext presence/address harvesting and long-term location
  correlation rejected in ADR 0033.
- **Expose a lightweight STUN-like UDP responder and automatic punching from
  unauthenticated rendezvous data:** rejected for open-reflection,
  amplification, SSRF, and presence-oracle exposure.
- **Enable DHT or hole punching on E0/E1:** rejected; DHT and QUIC cutoffs and
  constrained/radio energy budgets are deliberate, and existing parcel/mesh
  paths already serve those envelopes.
- **Implement all stages in one change:** rejected; staged default-off delivery
  keeps each new trust boundary reviewable and testable in isolation.
