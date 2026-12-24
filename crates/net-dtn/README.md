# quantlinks-net-dtn

Sans-io delay-tolerant networking for quantlinks: signed contact plans,
BPv7/LTP-informed bundles and custody transfer, earliest-delivery routing,
deep-space invariants, partition authority, and virtual-time contact
simulation. The crate is deterministic and free of ambient I/O, filesystem,
network, environment, and clock reads.

## Contact plans and time

- `ContactPlan` is versioned and ML-DSA-87 signed by its issuer with
  `PlanProvenance` (source, authority, import TAI). Contacts carry peer DID,
  start/end TAI, uplink/downlink rates, delay, jitter, cost, reliability, and
  guard time. `verify`, strict `encode`/`decode`, `active_contact`, and
  `reconcile_contact_plan` cover signature/version/provenance validation and
  observed-contact reconciliation tolerances.
- `TaiTime`, `UtcTime`, and `MissionClock` keep plans in TAI with injected
  TAI-UTC display offsets and mission-time input conversion.
- `import_dsn_lunanet_contacts` / `import_dsn_lunanet_plan` adapt DSN/LunaNet
  JSON schedules into validated contacts/plans.

## Bundles, custody, routing, deep space

- `Bundle` carries id, source/destination DIDs, creation/expiry, priority,
  custody flag, sequence, and bounded payload with strict binary codec.
- `CustodyLedger` records custody transfer receipts with
  `relay_custody_not_trust = true`; expired bundles and missing custody flags
  are rejected. `route_earliest` picks the earliest feasible guarded contact
  before expiry.
- `cross_envelope` provides one string-addressed message model across all envelopes:
  `plan_transport` selects E0 store-and-forward parcels below 10 kbps and
  E1–E3 direct streams otherwise; `fragment_message_for_e0`/`E0Reassembler`
  split/reassemble messages within the 231-byte E0 parcel payload budget; and
  `CrossEnvelopeNetwork` deterministically simulates Moon/E0 (5 kbps) to
  desktop/E3 (10 Gbps) relay delivery, E0-to-E0 messaging, reverse E3-to-E0
  delivery, contact-window store-and-forward, expiry, and quota rejection.
- `DeepSpaceProfile::moon_reference()` encodes the 2.56 s RTT, 1–10 Mbps down,
  256 kbps–1 Mbps up, 8–12 h contact/day, 14-day blackout, 1e-3 BER reference.
- `PartitionAuthority` combines leases with injected clock-skew confidence,
  offline revocation epoch bundles, and a large `LargeReplayWindow`.

## Virtual-time simulator

`simulate_contact_plan` advances bundles over scheduled contacts with blackout
window clipping, deterministic BER/reliability corruption, lease/authority
checks, and delivery/non-expiry semantics. `tests/phase12_dtn.rs` covers the
14-day blackout + clock skew scenario, expired bundles during blackout, BER
corruption, lease rejection, and replay/revocation authority.

## Tests and fuzz

- `tests/phase12_dtn.rs`: contact plan signature/version/provenance/
  reconciliation, DSN import, time scales, bundle/custody/routing, deep-space
  profile, replay/authority, and simulator blackout scenarios.
- `tests/fuzz_smoke.rs`, `fuzz/fuzz_targets/decode_contact_plan.rs`.
