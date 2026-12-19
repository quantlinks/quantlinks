# 0020 — Bounded storage-retention and quota soak coverage

- Status: accepted
- Date: 2026-12-20

## Context

Bounded restart, update, rotation, replay, and plugin quota soak tests
already existed, but operational retention/privacy surfaces still needed explicit
long-burst assertions: qlog byte-budget rotation with redaction, resolver cache
expiry/replacement/E0-air rejection, and blob-store quota/GC cycles under
repeated puts/evictions.

## Decision

Add focused bounded soak suites that exercise these surfaces with deterministic
inputs:

- `net-obs` qlog burst exceeding budget, anomaly retention, oversized drop, and
  secret redaction across snapshots;
- `net-resolver` 1,000-entry cache population, replacement cardinality, expiry,
  E0-air rejection, and TTL overflow rejection;
- `net-blobs` repeated quota-abuse and GC cycles asserting global accounting
  never exceeds the configured bound and removal/GC remains deterministic.

These tests run in the normal workspace Rust gate and do not require external
services, wall-clock thresholds, or hardware.

## Consequences

Retention/quota fail-open regressions now fail PR CI and pre-commit. Residual
performance limits under very large production state remain deployment
monitoring/operator concerns; no universal throughput or latency SLA is claimed.
