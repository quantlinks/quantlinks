# 0012 — Live transport, DoQ, Wintun, and serial hardware dependencies

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** maintainers

## Context

Live runtime integration replaces mock/model-only transport boundaries with live OS I/O and
QUIC/VPN/DNS/overlay/radio paths. That requires a small number of published
runtime crates plus platform-specific loading paths while preserving the CNSA
2.0 provider rules, AGPL-compatible licensing, strict cargo-deny duplicate
policy, and the approved-crate `unsafe` rule.

## Decision

- `net-transport-io` depends on published `noq = "=1.7.0"` with
  `default-features = false` and features `runtime-tokio` + `rustls-aws-lc-rs`.
  This shares the pinned `noq-proto 1.7.0` already used by
  `net-transport-proto`, avoids `ring` and `rustls-native-certs`, and drives real
  endpoint/connection handshakes, streams, and RFC 9221 datagrams over OS UDP.
- `rcgen = "0.14.12"` is dev-only in `net-transport-io` with
  `default-features = false` and feature `aws_lc_rs`, used to generate
  ephemeral loopback certificates for live transport/DoQ tests. No private key
  material is committed; `ring` is never enabled.
- DNS-over-QUIC uses the same `noq` endpoint with ALPN `doq`, explicit trust
  roots supplied by the caller, bounded per-step timeouts, and the strict DNS
  wire codec in `net-resolver` (no platform resolver fallback).
- `net-vpn` loads an architecture-matched `wintun.dll` dynamically through
  `windows-sys 0.61.2` only on Windows with the existing `wintun-embed` feature.
  The repository does not vendor the DLL; packaging remains responsible for
  placing the appropriate DLL alongside the executable. All FFI is inside the
  approved `net-vpn` crate and documented with `SAFETY` comments.
- `net-air-iface` uses optional `serial2 = "=0.2.41"` behind the existing
  `hardware` feature for real TTY/com-port framing, avoiding `libudev`.
  Deterministic/mock drivers and `#![forbid(unsafe_code)]` remain unchanged.
  BLE GATT fragmentation/reassembly is pure safe Rust; no BLE radio stack crate
  is added here.
- `net-overlay` adds the shared RPC packet codec/driver; live socket loops stay
  in the runtime layer rather than adding ambient I/O to the sans-io crate.
- No unpinned git dependencies, `ring`, `openssl`, or classical-only TLS stacks
  are introduced. `deny.toml` remains the authority; `cargo deny check` must pass
  for any upgrade.

## Consequences

- Live QUIC/DoQ, UDP reactor, resolver backup/restore, overlay RPC, and PTY
  serial tests run in Rust CI; Windows Wintun requires Windows platform CI with
  an architecture-matched `wintun.dll` for runtime packet tests.
- Upgrading `noq`, `serial2`, `rcgen`, or `windows-sys` requires re-running
  cargo-deny, license review, live loopback/PTY tests, and the platform CI
  matrix.
- Hardware-specific radio tests remain explicit opt-in/ignored lanes when no
  hardware is attached; loopback/PTY tests provide deterministic regression
  coverage in standard CI.
