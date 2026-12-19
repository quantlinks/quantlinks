# Configuration guide

quantlinks uses layered declarative TOML configuration, signed restrict-only
policy bundles, plan/apply diffs, and clear provenance. The machine-generated
[schema and reference](config-reference.md) are authoritative for every field.

## Layers and provenance

Resolution order:

1. compiled defaults (`ConfigDocument::defaults`)
2. system policy (optionally signed restrict-only policy)
3. user configuration (for example `config.toml` under the state directory)
4. session patch (temporary overrides, audited as a layer)

Each effective key carries provenance (`compiled-default`, `system-policy`,
`user-config`, `session-patch`). `netctl config explain --json` prints the
complete provenance chain; `netctl config plan` shows typed diffs, airtime
impact, torn-down sessions/tunnels, and envelope/suite/contact-plan effects.

## Minimal config file

```toml
[network]
listen_port = 9443
max_peers = 64
enable_dht = true

[vpn]
enabled = false
routes = ["10.42.0.0/16", "fd42::/64"]
dns_mode = "local-split"
kill_switch = false

[media]
video_enabled = false
ptt_enabled = false

[plugins]
enabled = false
```

`routes` entries must be valid IPv4/IPv6 CIDR prefixes. Host route programming
validates them again before invoking platform commands (Linux `ip`, macOS/BSD
`route`, Windows PowerShell `New-NetRoute`/`Remove-NetRoute`). Invalid or
whitespace/control-character routes fail closed without running a command.

See `config-schema.json` for enum values, ranges, and required fields.

## Planning and applying changes

Never edit live daemon state blindly. Stage a patch, review the plan, then apply
with explicit confirmation:

```sh
netctl config plan --patch desired.toml --json
netctl config apply --patch desired.toml --confirm
```

Apply requires the expected generation, enforces idempotency keys, and rejects
policy-violating or stale plans. The daemon journals intended host-network state
before applying routes/resolver/firewall changes and repairs orphans on restart.

## Policy bundles

Policy bundles (`PolicyBundle`, JSON Schema derived) can only restrict:

- allowed bands/regions/features/routing profiles/update channels/mirrors/
  languages must be subsets of the parent;
- deny-lists retain parent denials;
- duty cycle, dwell time, channel width, Tx power and feature bounds can only
  tighten; LBT cannot be disabled; suite floor can only rise;
- locale defaults/time zone/units cannot override a parent-set value.

Reference bundles live in `crates/net-policy/bundles/` and are named by
constraint class (`restricted-egress`, `high-duty-cycle`, `deep-space`) — never
by country. `netctl policy explain` shows effective value and provenance.

For E0 `field-relay`, a signed spectrum bundle is required for transmitting;
missing or invalid policy fails closed. Sign and verify policy offline/HSM with
the `SignedPolicyBundle::sign` library API; private keys never enter config or
logs.

## Intent presets and profiles

Presets select an envelope, routing profile, media policy, and rejection rules:

| Preset | Envelope | Routing | Media |
| --- | --- | --- | --- |
| Fast transfer | E3 | Direct multipath | None |
| Private browse | E2 | Direct multipath | None |
| Anonymous | E2 | Garlic mixnet | None |
| LAN mesh | E2 | Compact spanning mesh | None |
| Field | E0 | Constrained parcel | None |
| Deep space | E0 | Constrained parcel | Async notes |

See `policy.md` for envelope cutoffs, wire budgets, and transcript pinning.

## Updates and release configuration

Update channels (`stable`, `beta`, `nightly`) and trust roots are operator
inputs. The monotonic update counter is stored outside replaceable install
slots; A/B slots activate only after health checks. The live daemon control
plane is enabled with `netd --update-trust-root PATH --update-channel CHANNEL`
and stores slots, the signed counter, and the local counter-signing seed under
`<state-dir>/update/`; review updates with `netctl update plan --manifest PATH`
and apply them with `netctl --confirm update apply --manifest PATH --artifact
PATH`. Release signing and SBOMs are documented in
`update-signing.md`/`release-engineering.md`.

## Verification keys and files

- `netctl config explain` — effective values + provenance
- `docs/config-reference.md` — generated field reference
- `docs/config-schema.json` — JSON Schema
- `docs/policy.md` — policy/envelope rules
- `crates/net-config/src/schema.rs` — typed source definition
