# Settings workflow API

The `settings` feature owns typed configuration changes, preset expansion,
guided setup, onboarding state, and saved connection profiles. Call it with
`WorkflowCall` or `netctl workflow settings.<op> --args '<json>'`.

No operation takes or returns a binary payload, and the feature creates no
incoming requests. Operations ending in `get`, `list`, or `preview` are
read-only and work with a read-only session. All others need the config scope
and are refused while emergency stop is latched.

Every change goes through the daemon's plan/apply path, so schema, role, and
signed policy checks apply and the change is journaled and audited.

## Shared shapes

Keys are dotted paths such as `vpn.enabled`. Values are native JSON: booleans,
integers, strings, and arrays. `null` means unset.

**Warning**: `{code, key, message}`. Codes:

- Preset rules: `profile_mismatch`, `profile_not_allowed`,
  `profile_incompatible`, `garlic_required`, `link_rate_unsupported`,
  `dht_unsupported`, `vpn_unsupported`, `ptt_unsupported`,
  `video_unsupported`. In `warnings` these report a setting the daemon
  adjusted to fit the preset.
- `vpn_without_dns`: VPN is on with `vpn.dns_mode` disabled.
- `kill_switch_inactive`: the kill switch is on while VPN is off.
- `gate_closed`: VPN or media was enabled while its platform gate is closed.
- `lan_discovery_after_restart`: LAN discovery follows the new preset after a
  restart.
- `profile_not_saved`: setup applied but its profile could not be saved.

**Change**: `{key, old, new, apply}` where `apply` is `live` or `restart`.
`old` is the previously saved value, which for restart settings may itself
have been pending.

**Onboarding**:

```json
{"completed": true, "needed": false, "source": "setup",
 "completed_at_ms": 1800000000000, "generation": 3, "dismissed": false}
```

`source` is `setup`, `existing`, or `null`. `completed_at_ms` is 0 unless
`source` is `setup`. `needed` is true when setup is
neither completed nor dismissed; open the first-run wizard on that.

**Limits**:

```json
{"max_batch": 128, "max_list_items": 256, "max_toml_bytes": 1048576,
 "max_profiles": 32, "max_profile_name_bytes": 48,
 "max_profile_description_bytes": 160, "max_profile_toml_bytes": 16384,
 "max_display_name_bytes": 64, "max_storage_location_bytes": 4096,
 "max_route_bytes": 64}
```

All lengths are UTF-8 bytes. The whole JSON argument object of one call is
also limited to 1 MiB.

**State** (returned by `settings.get` and every applying operation):

```json
{
  "generation": 4,
  "values": {"vpn.enabled": true, "messaging.udp_bind": null},
  "restart_required": true,
  "pending": {"messaging.udp_bind": "0.0.0.0:9443"},
  "restart_failure": null,
  "preset": "fast-transfer",
  "consistent": true,
  "issues": [],
  "effective": {
    "display_name": "home",
    "storage_location": "/var/lib/node/workloads/dtn",
    "udp_bound": "0.0.0.0:51234",
    "default_udp_bind": "0.0.0.0:0",
    "lan_discovery": true,
    "dns_stub_listening": null,
    "host": {"kill_switch_armed": false, "dns_mode": "remote",
             "routes": [], "exit_node": ""}
  },
  "onboarding": {}
}
```

- `values` holds what is in effect now for every key.
- `pending` holds saved values that take effect at the next daemon start.
- `restart_failure` is `null` or `{keys, reason}` when saved restart settings
  could not start and the daemon restored the earlier values. The next
  restart-related change clears it.
- `issues` lists preset inconsistencies inherited from an older
  configuration. Applying the active preset repairs them.
- `effective.host` is the host network state the daemon observes, or `null`
  if it cannot be read. Use it for protection indicators.

**Applied** (result of applying operations): State plus `applied_generation`,
`changes` (list of Change), and `warnings`. A change that alters nothing
succeeds with empty `changes` and the same generation.

**Preview**:

```json
{"valid": true, "error": null, "generation": 4, "changes": [],
 "restart_required": false, "warnings": [], "toml": "", "plan": {},
 "resolved": {}}
```

A change that would be refused returns `valid: false` with `error` set and
`plan` and `resolved` null. Malformed arguments and a stale
`expected_generation` on `settings.setup.preview` are errors. `plan` is the same object `PlanConfig` returns. `toml` is a
patch for display and omits cleared values. `resolved` describes the result
in the setup intent shape.

## Reading settings

### `settings.get`

Args `{}` returns State. Args `{key}` returns
`{key, value, pending, pending_value, apply, generation}`. An unknown key is
an error.

### `settings.list`

Args `{}`. Returns `{generation, settings, limits}`. Each entry:

```json
{"key": "network.max_peers", "section": "network", "kind": "integer",
 "nullable": false, "default": 64, "description": "...", "options": [],
 "minimum": 1, "maximum": 4096, "min_length": null, "max_length": null,
 "min_items": null, "max_items": null, "apply": "live", "read_only": false,
 "locked_reason": null, "gate": null}
```

- `kind` is `boolean`, `integer`, `string`, `enum`, `list`, or `objects`.
- For lists, `options` and lengths describe each item. `objects` values are
  arrays of objects (`network.interfaces`).
- `version` appears in `values` but has no entry here.
- `options` for the routing profile keys reflect the active preset, and
  `locked_reason` explains a switch the active preset pins. Re-read the list
  after the preset changes.
- `gate` is the platform gate `{open, platform, reason, development}` for
  `vpn.enabled`, `media.ptt_enabled`, and `media.video_enabled`.

`radio.*`, `messaging.*`, `dns.*`, and `telemetry.ingest_*` apply after
restart. Everything else applies live. Read `apply` from each entry instead
of hard-coding this list.

## Changing settings

Applying operations accept an optional `expected_generation` and fail if the
configuration changed since. Without it they apply to the current state.

### `settings.set`

Args `{key, value, expected_generation?}`. Returns Applied. `value` is
required. `null` clears the setting: optional settings become unset and others
return to their default (`""` for `vpn.exit_node`, `[]` for lists).

Related keys the daemon adjusts in the same change:

- Changing `node.preset` expands that preset. Keys in the same batch override
  the expansion. Setting the active preset again does nothing unless the
  configuration is inconsistent.
- Turning `routing.allow_garlic` on also turns `routing.allow_relay` on.
- Turning `routing.allow_relay` off also turns `routing.allow_garlic` off.
- Setting `routing.default_profile` adds it to
  `network.allowed_routing_profiles`.

### `settings.set_many`

Args `{changes: {key: value, ...}, expected_generation?}`. Applies all or
nothing. An empty batch is an error. Use it for forms such as the VPN form and for paired keys like
`messaging.udp_peers` and `messaging.udp_peer_ids`.

### `settings.apply_toml`

Args `{toml, expected_generation?}` for the raw editor. It accepts
restart-required settings, expands a changed preset under the patch, and
enforces every preset rule. TOML cannot express clearing; use `settings.set`
for that. The older `ApplyConfig` call still refuses `radio`, `messaging`,
and `telemetry` changes and enforces only `profile_mismatch` and
`garlic_required`.

### `settings.preview`

Args: exactly one of `{changes}`, `{preset}`, `{toml}`, `{profile}`. Returns
Preview.

### `settings.restart.discard`

Args `{expected_generation?}`. Drops all pending restart settings. Returns
Applied.

### Errors

- Unknown key, unknown argument, wrong type, or value out of range.
- `node.role` cannot be changed, and `version` cannot be set.
- A change that introduces a preset inconsistency. Inconsistencies already
  present under the same preset do not block unrelated edits.
- Role or signed policy refusal, including `field` and `deep-space` without a
  signed spectrum policy.
- Selecting a blocked identity as `vpn.exit_node`, or enabling VPN with one.
- Restart settings that cannot start: unresolvable addresses, ports in use,
  missing telemetry token file, or radio settings outside spectrum policy.
- Restart settings on a node without a state directory.
- A `telemetry.public_submit_url` the collector client cannot parse.
- Stale `expected_generation`.

## Presets

### `settings.presets.list`

Args `{}`. Returns `{active, generation, presets}`. Each preset:

```json
{"id": "anonymous", "label_key": "preset.anonymous",
 "protects": "...", "exposes": "...", "envelope": "e2",
 "network_mode": "internet", "active": false, "available": true,
 "unavailable_reason": null, "default_profile": "garlic-mixnet",
 "allowed_profiles": ["garlic-mixnet"], "allow_relay": true,
 "allow_garlic": true, "enable_dht": true, "relay_required": true,
 "supports": {"discovery": true, "vpn": true, "ptt": true, "video": false},
 "adjustments": []}
```

`protects` and `exposes` are the authoritative privacy claims. `adjustments`
is a list of Warning for settings that applying this preset now would turn
off or clear. `allow_relay`, `allow_garlic`, and `enable_dht` are the values
applying it would produce on this node.

| Preset | Profile | Relay | Garlic | Discovery |
| --- | --- | --- | --- | --- |
| `fast-transfer` | `direct-multipath` | on | off | on |
| `private-browse` | `direct-multipath` | on | off | on |
| `anonymous` | `garlic-mixnet` | required | required | on |
| `lan-mesh` | `compact-spanning-mesh` | off | off | off |
| `field` | `constrained-parcel` | off | off | unavailable |
| `deep-space` | `constrained-parcel` | off | off | unavailable |

Optional relay and discovery defaults stay off when role or policy forbid
them.

### `settings.preset.apply`

Args `{preset, expected_generation?}`. Returns Applied. Expansion keeps
unrelated settings, clears an unsupported link rate, and turns off discovery,
VPN, or media the preset does not support. Each adjustment is in `warnings`. Reapplying the active preset resets its
relay and discovery switches to the preset defaults.

## Setup

### `settings.setup.get`

Args `{}`. Returns:

```json
{"onboarding": {}, "generation": 0, "defaults": {},
 "network_modes": [{"id": "internet", "preset": "fast-transfer",
                    "available": true, "unavailable_reason": null}],
 "presets": [], "exit_nodes": [{"endpoint": "...", "name": "Sam"}],
 "vpn_available": true, "vpn_gate": {}, "state_dir": "/var/lib/node",
 "limits": {}}
```

`defaults` is an intent object seeded from the current configuration. On first
run it includes the preset's defaults. `display_name` and `storage_location`
show effective values; `storage_location` is `null` when the role has no
store. `presets` has the same entries as `settings.presets.list`.
`exit_nodes` excludes blocked contacts. `vpn_available` reflects the role and
the preset in `defaults`.

### `settings.setup`

Args, all optional:

```json
{"display_name": "home", "network_mode": "internet", "preset": "private-browse",
 "relay": true, "discovery": true, "storage_location": null,
 "vpn": {"enabled": true, "routing_mode": "split", "exit_node": null,
         "dns_mode": "remote", "kill_switch": false},
 "save_profile": true, "expected_generation": 0}
```

- Omitted fields keep their current value. Sending `defaults` back unchanged
  is safe.
- `network_mode` is `internet`, `lan`, or `constrained`. It picks that mode's
  preset unless the active preset already belongs to it. A `preset` from a
  different mode is an error, so drop `preset`, `relay`, and `discovery` when
  previewing a mode change.
- The preset is expanded on first run and whenever it changes. `relay` and
  `discovery` override its defaults.
- `null` or `""` clears `display_name`, `storage_location`, and
  `vpn.exit_node`.
- `routing_mode` is `split` or `full`. `dns_mode` is `disabled`,
  `local-split`, or `remote`. Enabling VPN without `dns_mode` selects `remote`
  when DNS was disabled. While VPN is off, `defaults` shows `remote` in place
  of `disabled`.
- Completion is recorded with the apply and survives a crash between the two.
- `save_profile` (default true) creates or refreshes the `Guided setup`
  profile.

Returns Applied plus `profile` (the saved profile name or `null`). Setup may
be run again at any time.

A node seen for the first time counts as onboarded (`source: "existing"`) when
it has applied configuration, a non-default configuration, saved profiles, or
a role other than `desktop`.

### `settings.setup.preview`

Same args as `settings.setup`. Returns Preview. Use `resolved` to refresh
dependent controls after the user picks a mode or preset.

### `settings.setup.dismiss`

Args `{dismissed?}` (default true). Returns `{onboarding}`.

## Profiles

### `settings.profiles.list`

Args `{}`. Returns `{profiles, limits}`. Each profile is
`{name, description, toml, updated_at_ms, valid, error}`. Profiles stored
before strict parsing remain listed with `valid: false`.

### `settings.profile.save`

Args `{name, description?, toml?}`. Without `toml`, the daemon saves the
current preset, routing, and VPN settings except routes. Saving an existing
name replaces it. Returns the list plus `replaced` (boolean). Errors cover
invalid names, descriptions, or TOML and a full profile list.
The TOML must be a valid configuration patch with at least one setting and no
`secrets` or `node.role`.

### `settings.profile.apply`

Args `{name, expected_generation?}`. Returns Applied. A profile that names a
preset is brought in line with that preset.

### `settings.profile.delete`

Args `{name}`. Returns the list. An unknown name is an error.

## Snapshot

`system.snapshot` includes `settings`:
`{generation, preset, onboarding, restart_required, pending_keys}`.
