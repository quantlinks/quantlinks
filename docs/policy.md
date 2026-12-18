# Policy bundles, presets, and envelope cutoffs

Licensed under CC BY 4.0.

## Envelopes

| Envelope | Link rate | MTU | RTT | Transport | Key establishment | Discovery |
| --- | --- | --- | --- | --- | --- | --- |
| E0 Constrained | 5 bps – 10 kbps | 64–255 B | 2–600 s | Parcel (store-and-forward) | PSK + off-air PQ bootstrap; symmetric ratchet on air | DODAG + on-demand path request |
| E1 Narrowband | 10 kbps – 1 Mbps | 255–1,200 B | 0.2–5 s | Parcel + stream | Session ML-KEM-1024 | DODAG / announce |
| E2 Broadband | 1–100 Mbps | 1,200 B | 20 ms–2 s | QUIC | Hybrid PQ | Announce + DHT |
| E3 Fiber | 100 Mbps – 10 Gbps | 1,200 B (64 KB offload) | <20 ms | QUIC Multipath | Hybrid PQ | DHT + multipath |

`select_path_envelope` chooses per path. Hard cutoffs reject instead of
degrading: QUIC on E0 or RTT > 5 s; DHT below E2; per-message capability chains
below E2; interactive media at E0; plugin runtime and TUN workloads at E0.

## Wire budgets

`crates/net-envelope/budgets/baseline.json` is the committed baseline for E0
per-message and E3 per-flow byte declarations. The `check-wire-budgets` binary
(and `./scripts/lint.sh`) fails if any compiled declaration increases.

## Transcript pinning

`NegotiatedTranscript` binds the selected envelope, suite, suite floor, allowed
suites, and an explicit `SecurityState` (`FullyPostQuantum` or
`ClassicalTransportPqEndToEnd`). `verify_against` rejects envelope/suite floors
below policy or disallowed classical transport; there is no silent downgrade.

## Intent presets

| Preset | Default envelope | Default routing | Default media | Rejections |
| --- | --- | --- | --- | --- |
| Fast transfer | E3 | A: Direct/QNT Multipath | None | non-direct profile, E0/E1, full-duplex media |
| Private browse | E2 | A: Direct/QNT Multipath | None | non-direct profile, E0/E1 |
| Anonymous | E2 | C: Garlic mixnet | None | E3 or multi-gigabit rates, non-garlic profile, live video/full duplex |
| LAN mesh | E2 | B: Compact spanning mesh | None | non-mesh profile, E0/E1 |
| Field | E0 | D: Constrained parcel | None | non-parcel profile, E1+, non-async media, handshake below 10 kbps |
| Deep space | E0 | D: Constrained parcel | Async notes | non-parcel profile, E2/E3, full-duplex/live video |

Each preset exposes a protection statement and an exposure statement through
`IntentPreset::protects()` and `IntentPreset::exposes()`.

## PolicyBundle schema

A bundle is JSON matching `PolicyBundle` (`crates/net-policy/src/bundle.rs`,
`JsonSchema` derived; unknown fields rejected):

```json
{
  "version": 1,
  "bundle_id": "reference-high-duty-cycle",
  "constraint_class": "high-duty-cycle",
  "spectrum": {
    "allowed_bands": ["band-a", "band-b"],
    "max_duty_cycle_permille": 100,
    "max_dwell_time_ms": 4000,
    "max_tx_power_dbm": 20,
    "lbt_required": true,
    "max_channel_width_khz": 125
  },
  "residency": {
    "allowed_regions": ["region-a"],
    "restricted_data_classes": ["identity", "messages"]
  },
  "features": {
    "enabled_features": ["chat"],
    "disabled_features": ["plugin_runtime"],
    "allowed_routing_profiles": ["direct"]
  },
  "distribution": {
    "update_channels": ["stable"],
    "mirrors": ["mirror-a"],
    "legal_notices": ["notice-a"]
  },
  "locale": {
    "allowed_languages": ["en"],
    "default_language": "en",
    "fallback_languages": ["en"],
    "time_zone": "UTC",
    "units": "metric"
  },
  "suite_floor": 1
}
```

All sections and fields are optional except `version` (must be `1`) and
`bundle_id`. `suite_floor` is the only cryptographic field and may only be
raised by child layers. Reference bundles are data files in
`crates/net-policy/bundles/` (named by constraint class, never by country).
The shipped reference classes are `restricted-egress` (restricted network
egress and residency), `high-duty-cycle` (spectrum/duty-cycle limits for
constrained links), and `deep-space` (asynchronous contact-plan and feature
constraints).

## Layer merge and provenance

Layers resolve in order: compiled defaults, system policy, user configuration,
session overrides. `PolicyBundle::merge_restrictive` enforces:

- allow-lists (`allowed_bands`, `allowed_regions`, `enabled_features`,
  `allowed_routing_profiles`, `update_channels`, `mirrors`,
  `allowed_languages`, `fallback_languages`) must be subsets of the parent;
- deny-lists (`disabled_features`, `restricted_data_classes`, `legal_notices`)
  must retain every parent denial;
- `max_duty_cycle_permille`, `max_dwell_time_ms`, `max_channel_width_khz` may
  only decrease; `lbt_required` cannot go from `true` to `false`;
- `suite_floor` may only increase; `default_language`, `time_zone`, and `units`
  cannot override a parent-set value.

`EffectivePolicy` records each applied layer as a `ProvenanceEntry` and exposes
`ExplainValue` outputs (`explain_suite_floor`, `explain_max_duty_cycle`).
