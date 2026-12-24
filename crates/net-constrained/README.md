# quantlinks-net-constrained

Sans-io E0 constrained plane: deterministic, no ambient I/O, filesystem,
network, environment, or clock reads.

## Framing and addressing

- `frame`: E0 parcel frame with 24-byte per-message overhead (6-byte metadata
  header, 2-byte ratchet counter, fixed 16-byte tag) and a 6-byte SCHC-style
  compressed header on stable links. No truncated-tag mode exists.
- `address`: 8-byte global `Handle`, 4-byte `DagNodeId`, 2-byte `ServiceId`,
  compact `ParcelAddress`, verified `HandleBinding`, and signed
  `HandleRotation` for ceremony/E1+ rotation. Long identity keys never appear
  in on-air addresses.

## Off-air ceremony and E0 air ratchet

- `ceremony`: ML-KEM-1024 + PSK off-air ceremony bundle with ML-DSA-87
  identity document import/export; `accept_offline_ceremony` /
  `finish_offline_ceremony` derive a shared 32-byte symmetric key.
- `ratchet`: symmetric HKDF-SHA384 ratchet + AES-256-GCM per parcel with
  2-byte counter, fixed 16-byte tag, per-parcel forward-secret chain advance,
  and explicit rekey interval bound. The air path only accepts the
  symmetric-only `E0SymmetricCrypto` trait; tests assert no asymmetric
  operation is referenced by the air modules.

## Parcel, discovery, custody, simulation

- `parcel`: parcel envelope (message id, source/destination handles, expiry,
  priority, custody flag, sequence), sliding 128-entry per-source sequence
  window, message-id dedupe, per-source `SequenceVector` sync (no Bloom
  filters), and E0 fountain-profile (non-RFC-6330) 4-byte-id fountain symbols (128–256 B
  payload) with deterministic GF(256) Cauchy MDS decoding and final SHA-384
  object-hash verification.
- `dodag`: DODAG/RPL-style topology with ETX * airtime metric, Trickle timer
  with exponential suppression, local neighbor DIO broadcast, PoW-gated
  on-demand path requests and cached responses. `ensure_constrained_discovery`
  rejects flat flooding and DHT below E2.
- `custody`: quota/rate-limited custody queue, TTL/priority scheduling,
  sleeping-leaf store-and-forward drain, and signed/encrypted `SneakernetBundle`
  export/import with the same message id/expiry semantics.
- `simulation`: deterministic virtual-time 255 B MTU / 10-minute RTT / 100+
  node DODAG scenario over a lossy channel with per-message byte budgets and a
  `DutyCycleHook` (`DutyCycleBudget` for bounded windows).

## Tests and fuzz

- `tests/phase10_constrained.rs`: byte-exact E0/SCHC header sizes, address
  binding/rotation, ceremony roundtrip/shared-key derivation, ratchet/tamper
  and no-asymmetric air-path checks, sequence window/dedupe/vector, fountain
  parity decode/hash verify, DODAG/Trickle/PoW/cache/discovery policy,
  custody/rate/sneakernet, and 120-node virtual-time lossy scenario.
- `tests/fuzz_smoke.rs`, `fuzz/fuzz_targets/decode_parcel_frame.rs`,
  `decode_ceremony_bundle.rs`, and `decode_raptorq_symbol.rs`.
