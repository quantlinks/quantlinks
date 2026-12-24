# quantlinks-net-envelope

Operating envelopes, hard cutoffs, wire-cost budgets, transcript pinning, and
intent presets.

- `Envelope::{E0,E1,E2,E3}` + `EnvelopeSpec` define link rate, MTU, RTT,
  transport, key establishment, and discovery ranges.
- `select_path_envelope` maps a `PathProfile` to an envelope; links below
  10 kbps are E0 only, and links above 10 kbps with RTT > 5 s are rejected
  (`HardCutoff`) rather than silently degraded.
- `enforce_cutoff` rejects QUIC on E0, DHT and per-message capability chains
  below E2, interactive media at E0, and plugin/TUN workloads at E0.
- `budgets.rs` + `budgets/baseline.json` declare E0 per-message and E3 per-flow
  byte budgets; `cargo run -p quantlinks-net-envelope --bin check-wire-budgets` fails when a
  declaration increases over the committed baseline. The check is part of
  `./scripts/lint.sh`.
- `NegotiatedTranscript` pins envelope, suite, suite floor, allowed suites, and
  explicit `ClassicalTransportPqEndToEnd` state with `verify_against` downgrade
  checks.
- `IntentPreset` provides protection/exposure statements for Fast transfer,
  Private browse, Anonymous, LAN mesh, Field, and Deep space, plus
  `PresetRequest::validate` table-driven rejection rules.
