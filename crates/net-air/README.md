# quantlinks-net-air

Sans-io airtime ledger, regulatory profiles, CSMA/LBT, fragmentation, energy
metrics, audit semantics, and virtual-time airtime simulation. The crate is
deterministic and free of ambient I/O, filesystem, network, environment, and
clock reads.

## Regulatory profiles and ledger

- `RegulatoryProfile::from_policy` reads every spectrum field from a
  `PolicyBundle` (`allowed_bands`, `max_tx_power_dbm`,
  `max_duty_cycle_permille`, `max_dwell_time_ms`, `lbt_required`,
  `max_channel_width_khz`) and fails closed when any field is missing; there
  are no hardcoded country tables or branches.
- `AirtimeLedger` tracks per-node/interface/channel records in a rolling
  window. `predict` refuses unlawful/over-budget plans before transmit with
  typed errors (`BandNotAllowed`, `ChannelWidthExceeded`, `TxPowerExceeded`,
  `LbtRequired`, `DwellTimeExceeded`, `DutyCycleExceeded`, `TxBudgetExceeded`,
  `FrameTooLarge`); `record`/`transmit` commit plans and update
  `EnergyMetrics` (energy and airtime per delivered byte).
- `LedgerSnapshot` canonical encoding and `LedgerPersistence` hooks preserve
  regulatory audit history; `InMemoryLedgerPersistence` is the deterministic
  test hook.

## CSMA/LBT, fragmentation, audit

- `LbtController` implements deterministic listen-before-talk evaluation,
  exponential backoff, retry exhaustion, and success reset.
- `fragment_payload`/`FragmentReassembler` fragment to an envelope MTU with
  strict fragment framing and a `FecHook` interface owned by the resilience
  layer (`PassthroughFec` is the no-op default).
- `AirController` combines a bounded `TransmitQueue`, `AirtimeLedger`, and
  `AuditEvent` log; `emergency_stop` clears the transmit queue and records the
  dropped count while preserving the regulatory ledger for audit.

## Virtual-time gate

`check_airtime_gate` (binary `check-airtime-gate`) validates compiled E0
constants against `budgets/baseline.json`, simulates policy-driven
transmissions with duty-cycle and per-message byte-budget assertions, and
asserts 5 bps feasibility for a 100 KiB object. `AirDutyCycleHook` implements
the `net-constrained` duty-cycle hook over the ledger. The binary is
run by `./scripts/lint.sh rust` as an active CI gate.

## Tests

- `tests/phase11_air.rs`: policy-driven regulatory profiles, typed ledger
  refusals, rolling window/snapshot/persistence, emergency-stop audit
  preservation, CSMA/LBT backoff, fragmentation/FEC hooks, and simulator gate.
