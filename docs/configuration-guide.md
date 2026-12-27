# Configuration guide

quantlinks uses layered declarative TOML configuration, signed restrict-only
policy, deterministic provenance, and plan/apply diffs. The machine-generated
[configuration reference](config-reference.md) and
`docs/config-schema.json` are authoritative for every field and
constraint; the human-readable [settings reference](settings-reference.md)
explains each setting and its effect.

## Layers and file locations

Resolution order (lowest to highest precedence):

1. Compiled defaults (`ConfigDocument::defaults()`, `version = 1`).
2. System policy layers (`<state-dir>/policy.json`, optionally signed; may also
   be supplied as named MDM/GPO layers).
3. User configuration patch (`<state-dir>/config.toml`).
4. Session override patch (`<state-dir>/session-override.toml`).

Each effective key carries ordered provenance (`compiled_defaults`,
`system_policy`, `user_configuration`, `session_override`). A missing optional
file differs from a malformed file; malformed or oversized files fail closed.
Unknown keys are rejected. Legacy v0 documents using `crypto.min_suite` and
`network.dht` migrate to `crypto.suite_floor` and `network.enable_dht`.

`netctl config explain --json` prints effective values and complete provenance.
`netctl config plan` produces typed diffs and implications without mutating
state. Inspect `config-schema.json` for types, defaults, enums, ranges, and
patterns.

## Minimal configuration

```toml
version = 1

[node]
role = "desktop"
preset = "private-browse"

[network]
listen_port = 4433
max_peers = 64
enable_dht = true
allowed_routing_profiles = ["direct-multipath"]

[routing]
default_profile = "direct-multipath"
allow_relay = false
allow_garlic = false
max_hop_count = 4

[vpn]
enabled = false
split_tunnel = false
routes = []
dns_mode = "disabled"
kill_switch = false

[media]
ptt_enabled = false
video_enabled = false
max_video_fps = 2
max_video_bitrate_bps = 500000

[plugins]
enabled = false
max_memory_bytes = 16777216
max_fuel = 10000000
max_disk_bytes = 67108864
```

`vpn.routes` entries must be CIDR-like `address/prefix` strings and must not use
prefix length 0 (default routes such as `0.0.0.0/0` or `::/0` are rejected; use
`split_tunnel = false` for full tunnel instead). Host route programming
re-validates strict IPv4/IPv6 CIDRs before invoking platform commands (Linux
`ip`, macOS/BSD `route`, Windows `New-NetRoute`/`Remove-NetRoute`) and fails
closed on whitespace, control characters, malformed prefixes, or injection-like
strings.

Secret handles are references only:

```toml
[messaging]
udp_bind = "127.0.0.1:9443"
udp_peers = ["127.0.0.1:9444"]
udp_peer_ids = ["0123456789abcdef0123456789abcdef"]
bridge_radio = true
poll_interval_ms = 20
max_frames_per_poll = 256

[store_forward]
location = "/var/lib/quantlinks/store-forward"
max_bytes = 67108864
max_entries = 4096
message_expiry_secs = 2592000

[secrets]
node_key_handle = "keystore:node"
user_identity_handle = "keystore:user"
```

Store-and-forward settings let the app define exactly where custody data lives,
how much space it may consume, and when messages expire. Omitting `location`
keeps the default `<state-dir>/workloads/dtn`; relative paths resolve under the
state directory. Applying a new location migrates existing queued messages and
sneakernet bundles, while quota/expiry changes apply to the live runtime.

They must match `^keystore:[A-Za-z0-9._-]{1,119}$` and total length 10–128.
Raw keys, seeds, or `PRIVATE KEY` material are rejected.

## Validation rules

- `version` must be `1`; configuration files are limited to 1,048,576 bytes.
- `network.max_peers` is 1–4096; `network.allowed_routing_profiles` is
  non-empty and unique; `dht_bootstrap` entries are 1–255 bytes with no control
  characters.
- `crypto.suite_floor` must be non-zero; `rotation_months` is 1–120.
- `routing.max_hop_count` is 1–32; `allow_garlic = true` requires
  `allow_relay = true`.
- `media.max_video_fps` is 1–5; `max_video_bitrate_bps` is 100,000–2,000,000.
- Plugin limits must be non-zero and bounded (memory ≤ 1 GiB).
- `resilience.max_rtt_ms` is 1–600,000; `contact_plan_id` is 1–128 printable
  bytes when set.
- `messaging.udp_bind` is a `host:port`/`ip:port` address when set;
  `messaging.udp_peers` entries are `host:port` and `messaging.udp_peer_ids`
  lists one 32-hex mesh endpoint id per peer; `poll_interval_ms` is
  1–5,000 and `max_frames_per_poll` is 1–1,024. Messaging transport changes
  require restarting `netd`.
- `store_forward.location` is 1–4,096 printable bytes when set;
  `max_bytes`/`max_sneakernet_bytes` are 1 B–1 TiB; `max_entries` is
  1–1,000,000; `max_sneakernet_bundles` is 1–65,535;
  `message_expiry_secs` is 1 second–365 days.
- `node.display_name` is 1–64 printable bytes; `link_rate_bps` is non-zero when
  set.
- Cross-field and range rules are rendered in the generated configuration
  reference; update the schema/validation together.

## Planning and applying changes

Never edit live daemon state blindly. Stage a patch, review the plan, then apply
with an expected generation and explicit confirmation:

```sh
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop config plan \
  --expected-generation 0 --patch desired.toml --json
netctl --state-dir "$STATE" --role desktop config apply \
  --expected-generation 0 --patch desired.toml --confirm
```

`--desired 'INLINE TOML'` is accepted instead of `--file`/`--patch PATH`.
Applying requires the expected generation and an idempotency key, rejects stale
or policy-violating plans, and journals intended host-network state before
applying routes/resolver/firewall changes. Plans show typed changes, class,
blast radius, predicted airtime cost per day, torn-down sessions/tunnels,
affected envelopes, and suite/contact-plan implications. The UI enforces the
same Plan → diff review → confirmation → Apply flow.

## System configuration policy

System configuration policy (`ConfigPolicy` and signed `SignedConfigPolicy`)
can only restrict:

- allowed roles, presets, and routing profiles must be subsets;
- disable switches (DHT, relay, garlic, VPN, plugins, video, PTT) can only turn
  features off; `require_post_quantum` can only require true;
- `max_peers`, `max_hop_count`, `max_video_fps`, `max_video_bitrate_bps`,
  plugin resource caps, and `max_rtt_ms` can only tighten; `min_suite_floor`
  can only rise;
- loosening a parent layer fails with a policy violation.

## Deployment policy bundles

Signed `PolicyBundle` files (JSON, version 1) cover spectrum, residency,
features, distribution, locale, and `suite_floor`; see
[policy.md](policy.md) for schema and reference bundles. Supply one or more
bundles with `netd --policy-bundle PATH` (repeatable) or a dedicated role
binary; each file is bounded to 1,048,576 bytes, parsed strictly, and verified
before merge. E0/field operation requires a signed spectrum policy with non-zero
allowed duty cycle. Private signing keys stay offline/HSM; sign bundles with
`SignedPolicyBundle::sign` and never place key material in config or logs.

## Updates and release configuration

Update channels (`stable`, `beta`, `nightly`) and trust roots are operator
inputs:

```sh
netd --role headless-relay --state-dir "$STATE" \
  --update-trust-root dist/trust-root.json --update-channel stable \
  --update-source http://127.0.0.1:8080
netctl --state-dir "$STATE" --role headless-relay update plan \
  --manifest dist/signed-manifest.json --json
netctl --state-dir "$STATE" --role headless-relay update apply \
  --manifest dist/signed-manifest.json --artifact dist/quantlinks.tar.gz --confirm
```

The monotonic update counter is stored outside replaceable slots; A/B slots
activate only after health checks and roll back on failure. Remote URLs are
fetched only within the configured allowlist. State lives under
`<state-dir>/update/` (`slots/slot-a`, `slots/slot-b`, `counter.json`,
user-private `state-key.bin`). Keep it durable and back it up. Signing keys
never enter the daemon. See [update-signing.md](update-signing.md).

## Verification keys and files

- `netctl config explain --json` — effective values and provenance
- `docs/settings-reference.md` — human-readable settings explanations
- `docs/config-reference.md` — generated field/constraint reference
- `docs/config-schema.json` — JSON Schema used for forms and validation checks
- `docs/policy.md` — policy/envelope rules and schema
- `crates/net-config/src/schema.rs` — typed source definition and validation
