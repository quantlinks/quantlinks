# 0001 — Licence: AGPL-3.0-only for code, CC BY 4.0 for docs

- **Status:** accepted
- **Date:** 2026-12-16
- **Deciders:** project owner

## Context

The architecture requires the same licence for client, server, and network
daemons so there is no open-client/closed-network boundary. The initial
repository setup used MIT, which does not satisfy that requirement.

## Decision

- Code, including client, server, daemons, and network roles, is licensed
  **AGPL-3.0-only** (`LICENSE`).
- The architecture specification, documentation, conformance vectors, and
  whitepaper are licensed **CC BY 4.0** (`LICENSE-DOCS`).
- Contributions are accepted under the Developer Certificate of Origin (DCO)
  1.1; no Contributor Licence Agreement is required.

## Consequences

- Every role must remain self-hostable under AGPL-3.0-only.
- Dependency licence checks reject licences incompatible with AGPL-3.0-only or
  non-OSI licences in the network path.
- Community contributions are not relicensed; any commercial licence can cover
  only original code from the licensor.
- The project licence is not a dependency licence, so `deny.toml` remains a
  dependency allowlist.

## Alternatives considered

- **MIT / Apache-2.0:** rejected because they permit closing network roles
  behind proprietary services.
- **AGPL-3.0-or-later:** rejected; the architecture is explicit about
  AGPL-3.0-only for predictability.
- **CLA:** rejected; DCO sign-off preserves contributor ownership.
