# 0030 — Consent-based telemetry, authenticated collectors, and public datasets

- **Status:** accepted; consent UI/API, collector core, bounded ingest service, rotating unlinkable credential primitives, and bounded export-queue purge landed (node export/submission clients, ingest config/CLI, and collector runbooks remain follow-ups)
- **Date:** 2026-12-21
- **Deciders:** maintainers / owner

## Context

Telemetry is disabled by default and the reference collector receives
unauthenticated local HTTP OTLP for development. Sharing broader diagnostics is
not supported. A network-facing telemetry design needs to prevent unauthorized
submission and reading, give the node owner meaningful control, and allow
explicit public publication without turning private diagnostics into public
data.

## Decision

Treat telemetry egress as an opt-in capability and classify data into four
categories: local diagnostics, private export, public datasets, and manual
support bundles. Private export requires mutual node/collector authentication,
scoped expiring capabilities, signed sequence-protected batches, and a separate
operator capability for reads. No unauthenticated network telemetry or metrics
endpoint is introduced; local OTLP remains loopback-only.

Public telemetry is a separate, fixed public-safe projection built from typed
records, not a visibility toggle over private records. It excludes identities,
peer and service metadata, precise location and timing, logs, qlog, and
content. Anonymous publication is the default: submissions use single-use
unlinkable enrollment credentials and rotating telemetry keys. Aggregates
suppress small groups. Enabling private export or publication requires an
owner-scoped capability, step-up authentication, an exact payload preview, and
fresh consent when scope changes. Enabling never backfills old data; disabling
purges queued data immediately. Published aggregates cannot be recalled.

A typed telemetry schema with privacy classes is shared by the node, collector,
UI, and public-dataset validator. Free-form logs are never exported by this
path; support bundles remain a separate reviewed flow.

## Consequences

### Positive

- Unauthorized parties cannot submit to collectors, read private telemetry, or
  use telemetry endpoints as open storage.
- Users can see exactly what would leave the node before enabling it.
- Public statistics can exist without exposing operational identities or
  enabling inference from small groups.
- Privacy classification and schema checks are testable in CI.

### Negative / costs

- Blind enrollment credentials and rotating keys add protocol and collector
  complexity.
- Public datasets lose detail and require aggregation thresholds; some
  small-operator statistics cannot be published.
- Collector operation needs retention, deletion, audit, and abuse procedures.
- The UI must explain irreversible publication and third-party collection
  clearly.

### Follow-ups

- Specify the typed telemetry schema, credential format, collector endpoints,
  and aggregate suppression thresholds.
- Publish collector operation and revocation runbooks before enabling public
  ingestion outside tests.
- Replace any network use of the development OTLP collector with the
  authenticated protocol or a loopback-only deployment.

## Alternatives considered

- **Opt-out telemetry:** conflicts with the security and consent requirements.
- **Reuse OTLP with bearer tokens:** bearer credentials are weaker than
  identity-bound capabilities and do not solve public unlinkability or
  inference.
- **Publish a filtered copy of private records:** filtering is easy to get
  wrong and makes public disclosure depend on configuration rather than a fixed
  schema.
