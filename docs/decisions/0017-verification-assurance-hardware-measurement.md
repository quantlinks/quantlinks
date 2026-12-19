# 0017 — Verification closure, conformance v2, and author-run hardware measurements

- Status: accepted
- Date: 2026-12-18

## Context

Phases 25–28 delivered live transport, services, roles, desktop packaging, and
reference update/telemetry services. Model-level verification needed to close
gaps at live service boundaries, cover new untrusted parsers/state machines
with fuzzing/properties/formal checks, and record hardware-dependent energy and
post-quantum timing claims honestly.

## Decision

- Fuzz every untrusted boundary with libFuzzer targets and deterministic smoke
  corpora, including real `noq-proto` packet/coalesced-UDP mutation; seed
  corpus inputs deterministically and retain corpus/artifacts in scheduled CI.
- Expand Bolero property tests across policy merge, updates, sync codecs, E0
  headers, air fragmentation, DTN replay, and lease containment; add Kani
  proofs for E0 parcel/SCHC headers and lease containment alongside existing
  transport/auth/blobs harnesses; keep the pinned Kani/MSRV compatibility gate
  current.
- Add TSan and privileged Linux netns/TUN/resolver lanes alongside ASan/LSan
  and Miri boundary models.
- Publish `quantlinks-conformance-v2` vectors with JSON Schema metadata and
  `quantlinks-verify` support for live service boundaries, including negative,
  tamper, and replay cases.
- Make energy-per-byte and ML-DSA-87 timing harnesses opt-in, author-run, and
  metadata-bearing; never enforce wall-clock thresholds in default CI.
- Record supply-chain review with pinned upstream checks, cargo-deny/policy
  gates, diffable artifacts, and a documented cargo-vet equivalent until an
  external audit set exists.

## Consequences

Service boundaries are tested with executable vectors and adversarial inputs;
unmeasured hardware claims are explicit; CI adds platform-heavy scheduled lanes
and a privileged lane that skips only the TUN probe when `/dev/net/tun` is not
available. Wasmtime/noq/libcrux upstream maturity and operator key custody remain
explicit residual risks in `docs/threat-model.md`.
