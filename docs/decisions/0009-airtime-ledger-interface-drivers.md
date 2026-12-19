# 0009 — Airtime ledger, policy-driven regulatory profiles, and air-interface drivers

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The airtime layer provides `net-air` (airtime ledger, regulatory profiles, CSMA/LBT,
fragmentation, energy metrics, audit semantics, and virtual-time simulation)
and `net-air-iface` (deterministic RNode, KISS, AX.25, serial, BLE, and Pipe
drivers with framing/escaping and hot-plug/failure reporting). Regulatory
profiles must come from `PolicyBundle` data without hardcoded country tables,
and CI must gate duty-cycle, byte-budget, and 5 bps feasibility assertions.

## Decision

- Extend `SpectrumPolicy` with `max_tx_power_dbm: Option<i16>` (restrict-only
  merge) so every regulatory field used by `RegulatoryProfile` is data-driven:
  bands, power, duty cycle, dwell time, LBT, and channel width. Missing fields
  fail closed; no country branches exist.
- `AirtimeLedger` tracks per-node/interface/channel transmit records in a
  rolling window, predicts cost before transmit, refuses unlawful or over-budget
  plans with typed `AirError` variants, and exposes canonical
  `LedgerSnapshot` persistence hooks plus energy/airtime-per-delivered-byte
  metrics.
- CSMA/LBT is a deterministic backoff/retry state machine; fragmentation uses
  strict fragment framing with a `FecHook` trait owned by the resilience layer;
  emergency stop clears only the transmit queue and preserves ledger audit
  history.
- `net-air-iface` keeps `#![forbid(unsafe_code)]`, provides sans-io framing
  codecs for all six interface kinds, deterministic loopback/mock drivers, and
  a hot-plug/failure tracker. Hardware-dependent tests are ignored unless
  hardware is present; an optional `hardware` feature is reserved for future
  FFI.
- The `check-airtime-gate` binary is invoked by `./scripts/lint.sh rust` and
  checks the embedded `budgets/baseline.json` compiled E0 constants,
  policy-driven duty-cycle compliance, per-message byte budgets, and 5 bps
  100 KiB feasibility.

## Consequences

- Regulatory changes ship as policy bundle data, not code changes; invalid or
  incomplete bundles fail closed.
- Loopback/mock driver tests cover every interface framing path in CI without
  hardware; hardware-in-the-loop testing remains an explicit ignored follow-up.
- No actual hardware energy measurements or radio drivers beyond deterministic
  framing/driver paths are claimed here; hardware follow-ups remain.
