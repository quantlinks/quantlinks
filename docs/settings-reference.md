# Settings reference

The machine-generated [configuration reference](config-reference.md) and
`docs/config-schema.json` are authoritative for field types, defaults,
and constraints. This page explains every setting, where it lives, and how it is
validated and surfaced in the control plane.

## Where settings live

`netd` resolves configuration in four layers (lowest to highest priority):

1. Compiled defaults (`ConfigDocument::defaults()`, schema version `1`).
2. Signed, restrict-only system policy layers.
3. User configuration patch at `<state-dir>/config.toml`.
4. Session override patch at `<state-dir>/session-override.toml`.

`<state-dir>/policy.json` is the optional signed system configuration policy.
A patch may be partial TOML; unknown keys are rejected. Legacy v0 documents are
migrated automatically (`crypto.min_suite` becomes `crypto.suite_floor`,
`network.dht` becomes `network.enable_dht`). Configuration files are limited to
1,048,576 bytes. Each effective key carries ordered provenance from compiled
defaults through system policy, user configuration, and session override.

## Top-level fields

| Key | Type | Default | Description and restrictions |
| --- | --- | --- | --- |
| `version` | integer | `1` | Must be `1`. v0 is migrated; other versions fail closed. Read-only in the UI. |

## Node (`[node]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `node.role` | enum | `desktop` | `desktop`, `headless-relay`, `field-relay`, `appliance`, `ci`. Role controls exposed surfaces, identity keys, and workloads. |
| `node.preset` | enum | `fast-transfer` | `fast-transfer`, `private-browse`, `anonymous`, `lan-mesh`, `field`, `deep-space`. Selects envelope, routing, media, and rejection rules. |
| `node.display_name` | string or null | `null` | 1–64 printable bytes, no control characters. |
| `node.link_rate_bps` | integer or null | `null` | Optional measured link rate in bits/second; when set must be non-zero. Used for preset validation. |

## Network and discovery (`[network]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `network.listen_port` | integer | `4433` | Local listen port `0–65535`; `0` requests an ephemeral port. |
| `network.max_peers` | integer | `64` | `1–4096` maximum connected peers. Policy may only reduce it. |
| `network.enable_dht` | boolean | `false` | Enable Kademlia DHT discovery; DHT is an E2+ capability. |
| `network.dht_bootstrap` | array of strings | `[]` | Bootstrap endpoints, each 1–255 bytes with no control characters. |
| `network.allowed_routing_profiles` | array of enum | `["direct-multipath"]` | Non-empty, unique subset of `direct-multipath`, `compact-spanning-mesh`, `garlic-mixnet`, `constrained-parcel`. |
| `network.interfaces` | array of objects | `[]` | Up to 16 additional mesh interfaces (`name`, `kind` = `rnode`/`kiss`/`udp`/`quic`/`lan`/`relay`, `role` = `local`/`relay`/`uplink`, `enabled`, `mtu` 1–4096, optional serial `device`/`baud`). Entries are registry-only today; enabled additional interfaces are rejected by validation until a transport is wired. |

## Local DNS stub (`[dns]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `dns.stub_enabled` | boolean | `false` | Enable the local UDP DNS stub/forwarder. Changes are applied live. |
| `dns.stub_listen` | string | `127.0.0.1:5353` | UDP listen address (`host:port` or `ip:port`), 3–255 bytes. Keep loopback by default. |
| `dns.upstream` | string or null | `null` | Optional upstream UDP DNS resolver (`host:port` or `ip:port`), 3–255 bytes; `null` answers non-blocked queries locally or reports failure. |

## Contribution (`[contribution]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `contribution.upload_limit_kbps` | integer | `0` | Outbound traffic limit in kilobits per second, `0`–`10,000,000` (`0` means unlimited). |
| `contribution.download_limit_kbps` | integer | `0` | Inbound traffic limit in kilobits per second, `0`–`10,000,000` (`0` means unlimited). |
| `contribution.storage_limit_mib` | integer | `0` | Storage offered to store-and-forward and peer storage in MiB, `0`–`1,048,576` (`0` disables contribution). |

## Cryptography (`[crypto]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `crypto.suite_floor` | integer | `1` | Minimum suite ID; must be non-zero. Policy may only raise it. Suite v1 is CNSA 2.0. |
| `crypto.require_post_quantum` | boolean | `true` | Require post-quantum primitives; policy may enforce true. |
| `crypto.rotation_months` | integer | `12` | Key rotation interval `1–120` months. |

## Routing (`[routing]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `routing.default_profile` | enum | `direct-multipath` | One of `direct-multipath`, `compact-spanning-mesh`, `garlic-mixnet`, `constrained-parcel`. Must be permitted by policy and the configured allowed profiles. |
| `routing.allow_relay` | boolean | `false` | Permit relay-assisted paths. |
| `routing.allow_garlic` | boolean | `false` | Permit Profile C garlic mixnet paths. Requires `routing.allow_relay = true`. |
| `routing.max_hop_count` | integer | `4` | `1–32` maximum overlay hop count. Policy may only reduce it. |

## VPN and tunnels (`[vpn]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `vpn.enabled` | boolean | `false` | Enable VPN workload; unavailable on E0/field-relay roles. |
| `vpn.split_tunnel` | boolean | `false` | Enable split tunneling where the platform capability is actually available (see [networking-guide.md](networking-guide.md)). |
| `vpn.routes` | array of strings | `[]` | CIDR-like `address/prefix` route entries, each 1–64 bytes with no control characters; default routes (prefix length 0, e.g. `0.0.0.0/0` or `::/0`) are rejected—use `split_tunnel = false` for full tunnel. Host programming re-validates strict IPv4/IPv6 CIDRs before running OS commands. |
| `vpn.dns_mode` | enum | `disabled` | `disabled`, `local-split`, or `remote`. |
| `vpn.kill_switch` | boolean | `false` | Enable tunnel-liveness-bound kill switch. In the control-plane profile, kill-switch policy defaults on and blocks non-tunnel traffic while the tunnel is up and all non-loopback traffic while down/degraded. |
| `vpn.exit_node` | string | `""` | Preferred mesh endpoint identifier (32 lowercase hex characters) used as the VPN exit node. Empty lets the daemon choose; invalid values are rejected at validation and plan time. |

## Media (`[media]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `media.ptt_enabled` | boolean | `false` | Enable push-to-talk half-duplex audio. |
| `media.video_enabled` | boolean | `false` | Enable one-way live video (rejected at E0). |
| `media.max_video_fps` | integer | `2` | `1–5` maximum frames per second; policy may reduce. |
| `media.max_video_bitrate_bps` | integer | `500000` | `100000–2000000` (100 kbps–2 Mbps); policy may reduce. |

## Plugins (`[plugins]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `plugins.enabled` | boolean | `false` | Enable plugin runtime; unavailable on E0/field-relay and headless-relay surfaces. |
| `plugins.max_memory_bytes` | integer | `16777216` (16 MiB) | `1` byte–`1073741824` (1 GiB) hard cap. |
| `plugins.max_fuel` | integer | `10000000` | Non-zero Wasmtime fuel limit per instance; hard cap in plugin limits is 10,000,000,000. |
| `plugins.max_disk_bytes` | integer | `67108864` (64 MiB) | Non-zero plugin disk quota. |

## Resilience and contact plans (`[resilience]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `resilience.deep_space_mode` | boolean | `false` | Select asynchronous/contact-window operation and reject interactive assumptions. |
| `resilience.contact_plan_id` | string or null | `null` | Optional active contact-plan identifier, 1–128 printable bytes with no control characters. |
| `resilience.max_rtt_ms` | integer | `2000` | Maximum tolerated RTT `1–600000` ms. |

## Radio modem (`[radio]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `radio.enabled` | boolean | `false` | Enable the external USB-serial LoRa modem (RNode or KISS). Requires a signed spectrum policy bundle and a `ParcelE0` role; changing radio settings requires a `netd` restart. |
| `radio.kind` | enum | `rnode` | `rnode` (detect/configure handshake) or `kiss` (firmware-configured TNC; mirror modem parameters in `[radio]`). |
| `radio.region_preset` | enum or null | `null` | Regional modem preset `us915`, `eu868`, `au915`, `as923`, `in865`, or `kr920`; supplies defaults for unset frequency/bandwidth/SF/CR/TX-power fields. |
| `radio.device` | string or null | `null` | Serial device path or COM port, 1–255 printable bytes; required when enabled. |
| `radio.baud` | integer | `115200` | Serial baud rate, non-zero. |
| `radio.mtu` | integer | `255` | E0 payload MTU `1–255`. |
| `radio.frequency_hz` | integer or null | `null` | Carrier frequency in Hz, non-zero; required when enabled unless `region_preset` supplies it. |
| `radio.bandwidth_khz` | integer or null | `null` | Channel bandwidth in kHz, non-zero and within policy `max_channel_width_khz`; required when enabled unless `region_preset` supplies it. |
| `radio.spreading_factor` | integer or null | `null` | LoRa spreading factor `7–12`; required when enabled unless `region_preset` supplies it. |
| `radio.coding_rate` | integer or null | `null` | LoRa coding rate denominator `5–8` (4/5–4/8); required when enabled unless `region_preset` supplies it. |
| `radio.tx_power_dbm` | integer or null | `null` | Transmit power `-20–30` dBm, within policy `max_tx_power_dbm`; required when enabled unless `region_preset` supplies it. |

See the [LoRa radio hardware guide](radio-hardware.md) for board flashing and
verification.

## Messaging transport (`[messaging]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `messaging.udp_bind` | string or null | `null` | Optional UDP bind address (`ip:port` or resolvable `host:port`) for automatic live frame exchange. `null` uses an automatic ephemeral UDP bind. |
| `messaging.udp_peers` | array of strings | `[]` | UDP peer addresses (`host:port`) that receive outbound E0/E3 message frames. Inbound datagrams must authenticate through a mesh link session sealed to the configured peer endpoint; unauthenticated frames are rejected before inbox, relay, or peer-envelope learning. |
| `messaging.udp_peer_ids` | array of strings | `[]` | Expected 32-hex-character mesh `EndpointId` for each `udp_peers` entry (same length). Required to authenticate UDP peers. |
| `messaging.bridge_radio` | boolean | `true` | When `[radio]` is enabled, automatically bridges queued E0 frames to the radio modem and ingests received wire frames into the live messaging runtime. |
| `messaging.poll_interval_ms` | integer | `20` | Transport worker poll interval in milliseconds, 1–5,000. |
| `messaging.max_frames_per_poll` | integer | `256` | Maximum outbound frames drained per worker poll pass, 1–1,024. |

The daemon starts a background transport worker (binding an ephemeral UDP port
when `udp_bind` is unset) that drains `TransmitMessages` frames automatically,
establishes endpoint-pinned mesh link sessions to each configured
`udp_peers`/`udp_peer_ids` pair, sends sealed frames, and calls
`IngestMessageFrames` for reassembly, local delivery, and relay forwarding.
Unauthenticated datagrams are rejected and counted. Broadband roles (desktop,
headless-relay, appliance, ci) also broadcast privacy-preserving UDP LAN
discovery announcements on port 9477 and accept authenticated endpoints that
announce it, allowing a contact on the same LAN to connect without static peer
configuration; field/deep-space presets disable this discovery. Firewalls must
allow inbound UDP 9477 and the node's UDP messaging port.
When `[radio]` is enabled and `bridge_radio = true`, E0 frames are also sent
through the RNode/KISS modem and received wire frames are ingested
automatically. Messaging transport settings require a `netd` restart; check
the `frame-transport` diagnostics subsystem and `daemon_messaging_*` metrics.

## Telemetry (`[telemetry]`)

| Setting | Type | Default | Description |
| --- | --- | --- | --- |
| `telemetry.ingest_enabled` | boolean | `false` | Start the daemon-owned authenticated telemetry ingest worker; requires `ingest_admin_token_file` and a restart. |
| `telemetry.ingest_listen` | string | `127.0.0.1:4319` | Ingest bind as an `ip:port` socket address; keep loopback/private behind TLS or an authenticated tunnel. |
| `telemetry.ingest_window_ms` | integer | `3600000` | Public aggregation window in milliseconds (1 ms–24 h). |
| `telemetry.ingest_threshold` | integer | `2` | Minimum distinct-node cell threshold (2–10,000). |
| `telemetry.ingest_admin_token_file` | string or null | `null` | File containing the 64-hex-character ingest admin token; required when ingest is enabled. |
| `telemetry.public_submit_url` | string or null | `null` | Node-side public telemetry collector endpoint in HTTP `host:port` URL form used by the unlinkable submission client. |

## Store-and-forward (`[store_forward]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `store_forward.location` | string or null | `null` | Storage directory for durable custody, contact-plan, ledger, and sneakernet state. `null` uses `<state-dir>/workloads/dtn`; relative paths resolve under `<state-dir>`; absolute paths are used as-is. 1–4096 printable bytes with no control characters. |
| `store_forward.max_bytes` | integer | `67108864` (64 MiB) | Maximum bytes held in durable store-and-forward custody. Range 1 byte–1 TiB. Tightening the quota evicts lowest-priority/oldest messages after live reconfiguration. |
| `store_forward.max_entries` | integer | `4096` | Maximum queued store-and-forward messages. Range 1–1,000,000. |
| `store_forward.message_expiry_secs` | integer | `2592000` (30 days) | Default message expiry/TTL in seconds for messages created without an explicit expiry. Range 1 second–365 days. Covers lunar far-side blackout intervals while still expiring stale mail. |
| `store_forward.max_sneakernet_bundles` | integer | `64` | Maximum stored sneakernet bundles. Range 1–65,535. |
| `store_forward.max_sneakernet_bytes` | integer | `4194304` (4 MiB) | Maximum total sneakernet bundle bytes. Range 1 byte–1 TiB. |

Changes to `[store_forward]` apply live: quota/expiry updates take effect in the
running DTN runtime, and a new location migrates queued custody, sneakernet
bundles, contact-plan state, and the airtime ledger before switching. The
Resilience surface shows these values with provenance; Diagnostics reports the
active `store-forward` subsystem and metrics (`daemon_store_forward_bytes`,
`daemon_store_forward_max_bytes`, `daemon_store_forward_entries`,
`daemon_store_forward_message_expiry_secs`).

## Secrets (`[secrets]`)

| Key | Type | Default | Allowed values / effect |
| --- | --- | --- | --- |
| `secrets.node_key_handle` | string or null | `null` | Optional `keystore:<handle>` reference, total length 10–128, pattern `^keystore:[A-Za-z0-9._-]{1,119}$`. Never raw key material. |
| `secrets.user_identity_handle` | string or null | `null` | Optional user identity `keystore:<handle>` reference with the same syntax. |

Secret references are validated against `keystore:` handles; raw keys, seeds,
multiline values, or `PRIVATE KEY` markers are rejected. Key material belongs
only in the OS keystore/file custody backend.

## Validation and cross-field rules

- Configuration layers and signed system policy may only restrict values;
  loosening attempts fail closed.
- `routing.allow_garlic = true` requires `routing.allow_relay = true`.
- `vpn.routes` entries must be CIDR-like, must not include a default route
  (prefix length 0), and are strictly re-validated before host route commands.
- `network.dht_bootstrap` entries and all identifier string fields reject
  empty/oversized or control-character values.
- System policy layers can restrict allowed roles, presets, routing profiles,
  disable features, cap numeric bounds, and raise the suite floor; see
  [policy.md](policy.md) and the generated reference for the policy schema.
- E0/field operation and constrained-parcel routing require a signed spectrum
  policy with non-zero allowed duty cycle, supplied to `netd --policy-bundle`
  or a dedicated role binary.

## Signed policy bundle settings

`PolicyBundle` JSON uses version `1`, required `bundle_id`, optional
`constraint_class`, `spectrum`, `residency`, `features`, `distribution`,
`locale`, and `suite_floor`. All list entries must be non-empty; duty cycle is
in permille `0–1000`; dwell time/channel width must be non-zero; `suite_floor`
may only rise. Full tables and merge rules are in [policy.md](policy.md).

## UI settings behavior

The Settings surface renders every leaf configuration field above from the
generated JSON Schema with its description, default, constraint summary,
effective value, and provenance chain. Editing a field only stages a proposed
value in memory. Selecting **Stage settings preview** produces a typed TOML
patch and opens the Network surface with that draft; the change is applied only
after **Plan configuration**, reviewing the typed diff, and checking the
explicit confirmation box. No settings or preset change is applied silently.

## Service and platform settings not in TOML

- `netd --otlp-endpoint URL` enables telemetry export; omitted means disabled.
- `netd --update-trust-root PATH`, `--update-channel`, and `--update-source`
  configure signed updates.
- `netd --web --web-port N`, `--socket`, and `--session-file` control local
  administration; web mode is loopback-only and disabled by default.
- `quantlinks-desktop --diagnostics-url name=url` adds optional local HTTP
  probes to the Diagnostics surface.
- Platform TUN/driver, split-tunnel, and keystore capabilities are detected at
  runtime; see [networking-guide.md](networking-guide.md) and
  [identity-guide.md](identity-guide.md).
