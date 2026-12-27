# 0006 — Overlay DHT records, Profile A routing, and Profile B spanning mesh

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The overlay layer provides discovery and mesh routing foundations without introducing native
sockets: Kademlia-style DHT records modeled on HyperDHT for E2+, signed
peer address/identity bindings, single-attempt unannounce on suspend, Profile A
direct multipath selection with relay fallback, and Profile B compact
spanning-tree mesh over LAN multicast/IBSS and CGNAT links.

## Decision

- DHT record keys use SHA-384 domain-separated derivations: mutable keys under
  `hash(publicKey)` with ML-DSA-87 signatures and strict monotonic `seq`
  (rollback rejected), and immutable content-addressed keys. DHT operations
  enforce `HardCutoff::DhtDiscovery` (E2+) on construction and lookup.
- Peer address/identity binding is carried in signed mutable records that bind
  the DID, root-key short handle, direct/relay socket addresses, and sequence.
  Flat global announce flooding is rejected by policy; discovery is targeted
  DHT or receiver-driven LAN multicast/IBSS.
- Namespaced mutable records derive their key from
  `SHA-384("mutable-key" || namespace || publicKey)` so one identity can publish
  independent signed records (peer binding, service catalog) without sharing
  sequence state. Signed service catalogs advertise bounded descriptors (id,
  kind, label, locator, publication/expiry) under a dedicated namespace and are
  verified for signature, identity/handle binding, namespace, and monotonic
  sequence before a contact profile displays them.
- Unannounce on suspend is a single-attempt deterministic state machine with an
  explicit deadline; it never blocks standby or contact-window transitions and
  never retries within a suspend cycle.
- Profile A direct multipath path selection uses deterministic RTT/loss/
  bandwidth/ECN scoring over E2+ direct candidates with a relay fallback hook.
- Profile B uses signed soft-state CRDT-Set beacons/tree edges with generation
  highwater, LWW rank merge, expiry pruning, link/hop-dependent parent
  selection, cycle avoidance, greedy treespace routing, receiver-driven LAN
  multicast/IBSS helpers, and symmetric-CGNAT parent relay fallback.
- `net-overlay` is added to the ast-grep no-ambient-I/O sans-io rule set; all
  tests inject synthetic time and event delivery.

## Consequences

- DHT record parser/signature and seq monotonicity are fuzzed and property
  tested; churn, partition, and heal converge deterministically in simulation.
- Profile C garlic routing and Profile D constrained DODAG live in their own
  layers; `plan_rendezvous` rejects them explicitly.
- No new external dependencies are introduced.
