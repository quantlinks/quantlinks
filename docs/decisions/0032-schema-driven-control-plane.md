# 0032 — Schema-driven control plane and local-first web administration

- **Status:** accepted; implemented — action schema, generated references, UI coverage, docs completeness checks, persisted delegation enqueue/revoke API and CLI, and completion feature-coverage gates are implemented; administration remains loopback-only by design
- **Date:** 2026-12-21
- **Deciders:** maintainers / owner

## Context

Many capabilities were previously configured through files or CLI flags with
uneven UI coverage. The mesh, telemetry, and support features add interfaces,
routes, links, consent choices, and security-sensitive actions that need one
consistent schema-driven surface. Adding UI-only or
CLI-only paths would make authorization inconsistent and documentation drift
from the implementation.

## Decision

Make the versioned control API the single interface for configuration and
actions. One schema defines validation, API types, UI metadata, privacy
classification, capability requirements, and generated documentation. The web
UI and CLI are clients of the same API, and server-side policy enforces
authorization regardless of what the UI displays.

The local web UI remains loopback-only with a per-launch credential and strict
origin checks. Remote administration is not exposed as an unauthenticated
listener; remote management is carried through an authenticated local tunnel or
separately deployed edge authentication with short-lived scoped capabilities.
Sensitive actions require step-up authentication. Secrets are write-only.
Administrative actions are audited.

A completeness gate fails changes that add configuration, actions, or telemetry
without schema metadata, UI coverage, capability rules, and documentation. Read
models and event streams are bounded and coalesced so the UI does not compete
with packet forwarding.

## Consequences

### Positive

- Configuration behavior is consistent across UI, CLI, and API.
- Documentation and UI forms cannot silently drift from the schema.
- Authorization is tested once at the API boundary instead of per client.
- The UI can present validation and impact before changes are applied.

### Negative / costs

- Schema and code-generation work is required before feature UI can be built.
- Remote browser administration still requires an authenticated edge because
  browsers do not terminate quantlinks identity sessions directly.
- Completeness checks add friction to every new setting or action.

### Implementation notes

- Capability scopes and step-up rules are defined and enforced at the API
  boundary; remote administration stays behind authenticated transport/edges.
- Settings references and API references are generated from schemas and
  checked in CI.
- Playwright, negative authorization, and feature-coverage evidence gates cover
  every shipped surface.

## Alternatives considered

- **Build controls directly in the UI:** duplicates validation and policy,
  leaves CLI and API inconsistent, and makes authorization easy to bypass.
- **Config-file-only administration:** fails the requirement to control and
  configure everything from the web UI and hides important consent choices.
- **Expose the local web server remotely:** weakens the loopback security model
  and requires more authentication work than a separate paired remote mode.
