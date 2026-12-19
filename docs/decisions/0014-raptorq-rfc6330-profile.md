# 0014 — E0 fountain codec is a documented non-interoperable profile, not RFC 6330 RaptorQ

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** maintainers

## Context

Phase 10/12 introduced the E0 constrained fountain/erasure codec and labels
around it used terms such as "RaptorQ-compatible". The implementation is a
GF(256) Cauchy MDS/symbol profile framed in `net-constrained` and carried by
`net-blobs` root-hash wrappers; it does not implement RFC 6330 RaptorQ object
FEC encoding, symbol IDs, or decoding interoperable with an RFC 6330 peer.
Phase 27 requires an explicit decision and aligned conformance claims.

## Decision

- The current constrained fountain codec remains the **E0 constrained fountain
  profile**, a non-interoperable GF(256) MDS transport profile. It is not
  RFC 6330 RaptorQ and must not be described as RFC 6330 conformant or
  interoperable.
- Retain existing API identifiers that contain `RaptorQ` only where changing
  them would break wire/API compatibility; their documentation and crate
  READMEs must state the non-interoperable profile status and reference this
  ADR.
- Object integrity remains anchored by SHA-384 Merkle root hashes and session
  authentication, independent of the erasure-code inner profile.
- Any future RFC 6330 adoption must be introduced as a new versioned profile
  with interoperability vectors and an explicit peer negotiation path, not as
  a silent relabeling of the current codec.

## Consequences

- Conformance claims, manifest descriptions, and operator docs distinguish the
  E0 profile from RFC 6330 RaptorQ.
- Existing E0 peers remain wire-compatible with each other and tests continue
  to cover lossy-contact erasure recovery without claiming external RaptorQ
  interoperability.
- A future interoperable RFC 6330 transport requires an ADR, reference vectors,
  and peer capability negotiation.

## Alternatives considered

- **Adopt an RFC 6330 library now:** rejected for this phase because it adds a
  new dependency, wire version, capability negotiation, and vector/conformance
  scope; the current E0 profile already satisfies constrained transfer tests.
- **Keep the existing compatibility wording:** rejected because it overstates
  interoperability and would mislead implementers.
