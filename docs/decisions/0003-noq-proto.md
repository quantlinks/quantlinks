# 0003 — Use published `noq-proto 1.7.0` without default features

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The transport stack needs the QUIC Multipath, QAD, and QNT state machines. `noq-proto`
provides a sans-io implementation and published crates; its default features
enable `ring`, which is banned by the CNSA 2.0 suite policy. The workspace also
has a strict cargo-deny duplicate-version/ban gate.

## Decision

- Depend on published `noq-proto = "=1.7.0"` with `default-features = false`
  and feature `rustls-aws-lc-rs`, so TLS uses `rustls` + `aws-lc-rs` without
  pulling `ring`.
- Do not vendor a fork. Track the pinned upstream version and revisit if QUIC
  extension drafts require patches.
- Consciously update `deny.toml`: skip the duplicate `syn` 2/3 proc-macro
  versions required by the graph, and allow `chacha20` only as a transitive RNG
  dependency of `noq-proto`'s `rand` (not as a protocol cipher);
  `chacha20poly1305` remains banned.

## Consequences

- `cargo deny check` remains the authority for new dependency bans/duplicates.
- `net-transport-proto` carries a documented `clippy::multiple_crate_versions`
  exception because workspace clippy's cargo lint sees the same proc-macro
  duplicate.
- Upgrading `noq-proto` requires re-running deny, clippy, and the session
  property/qlog tests.
