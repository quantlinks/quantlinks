# 0008 — Constrained E0 parcel framing, ceremony ratchet, and durable custody

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

> Naming note: ADR 0014 records that the E0 fountain codec is a documented
> non-interoperable profile, not RFC 6330 RaptorQ. Historical
> "RaptorQ-compatible" wording in this record is retained.

## Context

The constrained layer provides the E0 constrained plane (`net-constrained`) and durable custody
storage (`net-parcel`): 24-byte parcel overhead with SCHC compression, off-air
post-quantum trust ceremony import/export, symmetric per-parcel ratchet, DODAG
discovery with Trickle and PoW-gated path requests, RaptorQ-compatible fountain
symbols, virtual-time simulation, and crash-safe custody storage.

## Decision

- E0 parcel overhead is exactly 24 bytes: a 6-byte metadata header (version/type/
  flags, TTL/hop, link label, sequence), 2-byte ratchet counter, and fixed
  16-byte authentication tag; no truncated-tag mode. Stable links use a 6-byte
  SCHC-style header while retaining the fixed 16-byte tag.
- E0 addresses carry only 8-byte handles, 4-byte DAG node ids, and 2-byte
  service ids; long identity keys travel only in off-air ceremony bundles or
  E1+ rotations. The ceremony uses ML-KEM-1024 + PSK and ML-DSA-87 identity
  documents. On-air parcel protection is a symmetric HKDF-SHA384 ratchet with
  AES-256-GCM, a 2-byte counter, fixed 16-byte tag, and a bounded rekey
  interval; the air-path module exposes only a symmetric-only crypto trait and
  has a test assertion that no asymmetric operations are referenced.
- Discovery uses a DODAG/RPL-style topology with ETX * airtime rank, Trickle
  timers, local neighbor DIO broadcast, and PoW-gated on-demand path requests
  with cached responses. Flat announce flooding is rejected and DHT is rejected
  below E2; Profile D constrained parcel rendezvous plans enable no DHT,
  flood, or LAN announce.
- Parcels carry message id, source/destination handles, expiry, priority,
  custody flag, and sequence. Dedupe uses message ids plus a 128-entry
  per-source sequence window and per-source sequence vectors (no Bloom
  filters). RaptorQ-compatible fountain symbols use 4-byte ids with 128–256 B
  payloads and verify reconstructed objects against the SHA-384 object hash.
- `net-parcel` uses redb with one write transaction per mutation for durable
  custody records, TTL/priority scheduling, sequence vector persistence,
  sneakernet bundle storage, GC/quota accounting, and crash-recovery tests.
- The wire-budget baseline adds the 24-byte parcel header, 6-byte SCHC header,
  2-byte counter, 16-byte tag, and 4-byte RaptorQ symbol id declarations.

## Consequences

- E0 parsing, ceremony bundle, and fountain symbol decoders are fuzzed; the
  120-node virtual-time lossy scenario and 10-minute RTT/255-byte MTU budgets
  are tested offline, including duty-cycle hooks.
- No asymmetric operation is permitted on the E0 air path; changing that
  requires a new ADR and protocol review.
- Radio/airtime ledger drivers and contact plans/delay-tolerant lease semantics
  are provided by the airtime and delay-tolerant layers.
