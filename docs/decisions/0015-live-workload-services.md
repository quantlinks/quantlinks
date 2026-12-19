# 0015 — Live daemon workload services and HTTP/3 gateway dependency path

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** maintainers

## Context

Live workload services turn sans-io workload crates into daemon services: a loopback
HTTP/3/TLS gateway, durable blob/site/sync services, E0 DTN/custody/radio loop,
media engine boundary, plugin host resources, and role-scoped workload matrix.
The workspace already pins `noq`/rustls with aws-lc-rs for QUIC, and requires
bounded dependency versions and loopback-only TLS.

## Decision

- Add `h3` pinned to `=0.0.9` with a small transport-trait adapter over the
  workspace's existing `noq` QUIC stack (no second QUIC/TLS stack, no quinn/ring
  dependency), using `rustls-aws-lc-rs` TLS 1.3 and no ambient trust store for
  the local HTTP/3 gateway. The gateway binds loopback only, requires TLS 1.3
  (`h3` ALPN), and verifies manifests/Merkle ranges before writing response
  bodies.
- Persist site manifests/aliases (`DiskSiteStore`), blobs (`BlobStore`), CRDT
  sync rooms/checkpoints/receipts (`PersistentSyncRoom`), and E0 custody/contact/
  ledger state (redb plus atomic snapshot files) under the daemon state
  directory. Missing or omitted durable state remains an explicit operation
  error rather than an ambient fallback.
- Register role-authorized workloads with the supervisor and refuse unknown or
  wrong-role workload actions before dispatch. Gateway TLS material is generated
  locally and stored under the state directory; no public DNS or ambient trust
  fallback is allowed.
- Durable emergency stop closes the gateway and stops workloads while preserving
  identity, ledger, custody, and sync files.

## Consequences

- `cargo deny` governs the added HTTP/3 stack and TLS provider; the gateway has
  live loopback HTTP/3 integration tests and fail-closed error mapping.
- The live gateway runtime is created only when the gateway workload is bound,
  keeping non-gateway roles and tests free of background sockets.
- Site/blob/sync/DTN state survives restart when `with_state_dir` is configured;
  test harnesses without durable state exercise role and lifecycle behavior only.

## Alternatives considered

- **Keep sans-io planning only:** rejected because live workload services require
  a local HTTP/3/TLS serving path.
- **Use HTTP/1.1 over ad-hoc TLS:** rejected because the gateway explicitly
  targets HTTP/3 and the existing stack already provides QUIC/aws-lc-rs.
