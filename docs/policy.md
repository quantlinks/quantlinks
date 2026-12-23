# Policy bundles, presets, and envelope cutoffs

Licensed under CC BY 4.0. This page defines operating envelopes, wire-cost
budgets, transcript pinning, intent presets, and the signed restrict-only
`PolicyBundle` schema. See [settings-reference.md](settings-reference.md) for
configuration keys and [constrained-guide.md](constrained-guide.md) for E0
spectrum/regulatory behavior.

## Envelopes

| Envelope | Link rate | MTU | RTT | Transport | Key establishment | Discovery |
| --- | --- | --- | --- | --- | --- | --- |
| E0 Constrained | 5 bps–10 kbps | 64–255 B | 2–600 s | Parcel (store-and-forward) | PSK + off-air PQ bootstrap; symmetric ratchet on air | DODAG + on-demand path request |
| E1 Narrowband | 10 kbps–1 Mbps | 255–1,200 B | 0.2–5 s | Parcel + stream | Session ML-KEM-1024 | DODAG / announce |
| E2 Broadband | 1–100 Mbps | 1,200 B | 20 ms–2 s | QUIC | Hybrid PQ | Announce + DHT |
| E3 Fiber | 100 Mbps–10 Gbps | 1,200 B (64 KB offload) | <20 ms | QUIC Multipath | Hybrid PQ | DHT + multipath |

`select_path_envelope` chooses per path. Hard cutoffs reject rather than
degrade: QUIC on E0 or RTT > 5 s; DHT below E2; per-message capability chains
below E2; interactive media at E0; plugin runtime and TUN workloads at E0.
Links above 10 kbps with RTT > 5 s are rejected.

## Wire budgets and transcript pinning

`crates/net-envelope/budgets/baseline.json` is the committed baseline for E0
per-message and E3 per-flow byte declarations. The `check-wire-budgets` binary
(and `./scripts/lint.sh policy`/asset gates) fails if any compiled declaration
increases.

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

Each preset exposes a protection statement and exposure statement through
`IntentPreset::protects()` and `IntentPreset::exposes()` and in the control
plane.

## PolicyBundle schema

A bundle is JSON matching `PolicyBundle` (`crates/net-policy/src/bundle.rs`,
JSON Schema derived; unknown fields rejected). Version `1` and non-empty
`bundle_id` are required; all sections/fields are optional. Maximum serialized
bundle size accepted by `netd --policy-bundle` is 1,048,576 bytes.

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
    "allowed_routing_profiles": ["direct-multipath"]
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

### Field descriptions and restrictions

| Section | Field | Type / restriction |
| --- | --- | --- |
| root | `version` | Must be `1`. |
| root | `bundle_id` | Required non-empty string. |
| root | `constraint_class` | Optional non-empty string; reference classes are `restricted-egress`, `high-duty-cycle`, `deep-space` (never country names). |
| root | `suite_floor` | Optional non-zero u16; may only rise; cryptography is not a loosening dimension. |
| `spectrum` | `allowed_bands` | List of non-empty band identifiers; child must be a subset. |
| `spectrum` | `max_duty_cycle_permille` | `0–1000` (1000 = 100%); child may only decrease. Zero allowed duty cycle disables transmit and is refused for E0. |
| `spectrum` | `max_dwell_time_ms` | Non-zero milliseconds; child may only decrease. |
| `spectrum` | `max_tx_power_dbm` | Signed dBm; child may only decrease. |
| `spectrum` | `lbt_required` | Boolean; true cannot be disabled by a child. |
| `spectrum` | `max_channel_width_khz` | Non-zero kHz; child may only decrease. |
| `residency` | `allowed_regions` | Non-empty string list; subset-only. |
| `residency` | `restricted_data_classes` | Deny-list; child retains all parent denials. |
| `features` | `enabled_features`, `disabled_features`, `allowed_routing_profiles` | List entries non-empty; allow-lists subset-only, deny-lists retained. Daemon enforces disabled features over config (plugins, VPN, media, video, PTT, DHT, relay, garlic, deep-space) and allowed routing profiles. |
| `distribution` | `update_channels`, `mirrors`, `legal_notices` | Non-empty lists; allow-lists subset-only, legal notice denials retained. |
| `locale` | `allowed_languages`, `default_language`, `fallback_languages`, `time_zone`, `units` | Non-empty lists/strings; allow-lists subset-only; defaults cannot override a parent-set value. |

Reference bundles are data files in `crates/net-policy/bundles/`:

- `restricted-egress` — restricts network egress/residency, disables plugin
  runtime and DHT bootstrap, and pins distribution to stable/mirror-a.
- `high-duty-cycle` — spectrum/duty-cycle bounds for constrained links, disables
  plugin runtime.
- `deep-space` — asynchronous/constrained contact-plan settings, limited bands,
  low duty cycle/dwell/channel width, async media features, constrained-parcel
  routing, and locale/time-zone defaults.

## Layer merge and provenance

Layers resolve in order: compiled defaults, system policy, user configuration,
session overrides. `PolicyBundle::merge_restrictive` enforces:

- allow-lists (`allowed_bands`, `allowed_regions`, `enabled_features`,
  `allowed_routing_profiles`, `update_channels`, `mirrors`,
  `allowed_languages`, `fallback_languages`) must be subsets of the parent;
- deny-lists (`disabled_features`, `restricted_data_classes`, `legal_notices`)
  must retain every parent denial;
- `max_duty_cycle_permille`, `max_dwell_time_ms`, `max_channel_width_khz`,
  `max_tx_power_dbm` may only decrease; `lbt_required` cannot go from `true` to
  `false`;
- `suite_floor` may only increase; `default_language`, `time_zone`, and `units`
  cannot override a parent-set value.

`EffectivePolicy` records each applied layer as a `ProvenanceEntry` and exposes
`ExplainValue` outputs (`explain_suite_floor`, `explain_max_duty_cycle`).
`netctl policy explain` and the Policy surface show effective values and the
provenance chain. Signature verification, issuer DID checks, validation, and
restriction-checks fail closed.

## Supplying and signing bundles

Use the offline `quantlinks-policy-sign` helper on an issuer machine to create
and sign deployment bundles, then supply the signed JSON to `netd`:

```sh
# Create a software issuer seed file (mode 0600) - keep it offline
quantlinks-policy-sign keygen --out issuer.key

# Sign a built-in reference bundle or a custom PolicyBundle JSON file
quantlinks-policy-sign sign --reference high-duty-cycle \
  --key issuer.key --out spectrum-policy.json
quantlinks-policy-sign sign --input custom-policy.json \
  --key issuer.key --out spectrum-policy.json --force

# Verify locally and pin the expected issuer DID
quantlinks-policy-sign verify --input spectrum-policy.json --issuer did:key:z...
quantlinks-policy-sign verify --input spectrum-policy.json --json

# Field node with a signed spectrum bundle (repeat flag for multiple layers)
netd --role field-relay --state-dir "$STATE" --policy-bundle spectrum-policy.json

# Inspect effective policy provenance
netctl --state-dir "$STATE" --role field-relay policy explain --json
```

`quantlinks-policy-sign` is strictly offline: it never contacts `netd`, opens
sockets, or reads daemon state. `keygen` writes a 32-byte hex software seed
file, not an HSM-backed key; production issuers should keep it offline or use
`SignedPolicyBundle::sign` with their HSM/offline signer. Private keys never
enter config, logs, or the daemon state directory. The signing helper rejects
group/other-readable key files, enforces the 1 MiB bundle size cap, validates
the bundle, and self-verifies before writing. For system configuration policy
(allowed roles/presets/feature disables/bounds), use signed `ConfigPolicy`
layers; see [configuration-guide.md](configuration-guide.md).
