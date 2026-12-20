# Hardware measurement evidence

Quantlinks does not claim universal hardware throughput, energy-per-delivered-byte,
or ML-DSA-87 latency/timing SLAs from CI-host or single-machine measurements.

`scripts/verify/hardware-measurements.sh` writes an author-run metadata report
to `target/hardware/metadata.json` (host, board label, tool versions, commit,
and explicit non-claim labels). With `QUANTLINKS_HARDWARE=1` it additionally runs:

- `crates/net-crypto/examples/ml_dsa_timing.rs` for ML-DSA-87 sign+verify
  timing distribution metadata (integer nanoseconds, `threshold_enforced: false`);
- `crates/net-release/examples/energy_harness.rs` for deterministic energy model
  samples per delivered byte;
- the feature-gated `net-air-iface` hardware-loop attachment test when
  `QUANTLINKS_SERIAL_DEVICE` or `QUANTLINKS_BLE_DEVICE` is supplied.

Reports are labeled `author_run: true` and never used as universal CI
thresholds. Real target-radio energy measurements and bursty-load timing
validation remain tracked risks until measured on named target hardware; see
`docs/threat-model.md` and the template in `hardware-template.json`.
The committed host-only author run `author-run-host.json` records
ML-DSA-87 host timing and model energy samples with explicit unmeasured
hardware/radio claims; it is evidence, never a CI threshold.

For external LoRa modems, set `QUANTLINKS_HARDWARE=1`,
`QUANTLINKS_SERIAL_DEVICE`, and `QUANTLINKS_SERIAL_KIND` (`rnode` or `kiss`)
to exercise the optional hardware-loop attachment test. Record the board model
and RNode/KISS firmware identity alongside the measurement metadata; see the
[LoRa radio hardware guide](../radio-hardware.md).
