# Governance

quantlinks is an open network stack whose protocol, name, and reference
implementations are intended to remain independent of any single company.

## Principles

- **Self-hostable roles.** Every network role (relay, gateway, bootstrap/DHT,
  transport node, propagation node, identity tooling, update server, telemetry
  collector, telemetry ingest) has a published reference implementation in this
  repository under AGPL-3.0-only. A role available only as a hosted service is
  a design defect.
- **No open-core split.** No feature needed to run a network is reserved for a
  paid tier.
- **No protocol-level meter.** No mandatory toll, paid relay, metered identity,
  or vendor account.
- **Untrusted gateways; zero-gateway default.** End-to-end security does not
  depend on relays or gateways, and zero-relay operation is tested.
- **No central attestation.** Trust anchors are local and cryptographic.
- **Telemetry is opt-in and endpoint-neutral.** Disabling telemetry keeps the
  product fully functional.
- **No lawful-intercept backdoor.** Content inspection is out of scope.

## Licensing and contributions

- Code: AGPL-3.0-only (`LICENSE`). Docs, specification, and conformance
  vectors: CC BY 4.0 (`LICENSE-DOCS`).
- Contributions require a DCO 1.1 sign-off; no CLA and no copyright assignment.
- No relicensing of community contributions. Any commercial licence can cover
  only original code written by the licensor.
- See [docs/decisions/0001-license.md](docs/decisions/0001-license.md).

## Decision making

- Day-to-day decisions use lazy consensus among maintainers on issues and PRs.
- Architecture, licence, governance, and wire-format changes need an ADR in
  `docs/decisions/` and review by maintainers.
- The architecture whitepaper is the source of truth for protocol behavior.
- Disagreements are resolved by rough consensus; persistent objections and
  alternatives are recorded in the ADR.
- Security disclosure follows [SECURITY.md](SECURITY.md) with no private
  early-access tier.

## Stewardship and forks

- The protocol is not the company, and the name is not the protocol.
- The specification and conformance vectors are published under CC BY 4.0 for
  any implementation to use.
- Name and marks are held for the project and governed under
  [TRADEMARK.md](TRADEMARK.md).
- Forks may use the code freely under AGPL-3.0-only; a fork distributed under
  the project name must choose a different name as described in the trademark
  policy.
- Future maintainers cannot close a network role by moving it behind a hosted
  service; the commons invariants and clean-room acceptance tests are the
  safeguard.

## Roles

Node roles and self-hostable network roles are listed in
[docs/roles.md](docs/roles.md), including `quantlinks-telemetry-collector`
and `quantlinks-telemetry-ingest`.
