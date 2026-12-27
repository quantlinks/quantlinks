# quantlinks configuration reference

Generated from `ConfigDocument::json_schema()` (`crates/net-config`).

Schema version: `1`.

Root type: `ConfigDocument`.

Complete declarative configuration document.

## Top-level fields

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `contribution` | `ContributionConfig` | Bandwidth shaping and storage contribution preferences. |  | `{"download_limit_kbps":0,"storage_limit_mib":0,"upload_limit_kbps":0}` |
| `crypto` | `CryptoConfig` | Crypto settings. |  | `{"require_post_quantum":true,"rotation_months":12,"suite_floor":1}` |
| `dns` | `DnsConfig` | Local DNS stub and forwarding settings. |  | `{"stub_enabled":false,"stub_listen":"127.0.0.1:5353","upstream":null}` |
| `media` | `MediaConfig` | Media settings. |  | `{"max_video_bitrate_bps":500000,"max_video_fps":2,"ptt_enabled":false,"video_enabled":false}` |
| `messaging` | `MessagingConfig` | Automatic live frame transport settings. |  | `{"bridge_radio":true,"max_frames_per_poll":256,"poll_interval_ms":20,"udp_bind":null,"udp_peer_ids":[],"udp_peers":[]}` |
| `network` | `NetworkConfig` | Network settings. |  | `{"allowed_routing_profiles":["direct-multipath"],"dht_bootstrap":[],"enable_dht":false,"interfaces":[],"listen_port":4433,"max_peers":64}` |
| `node` | `NodeConfig` | Node settings. |  | `{"display_name":null,"link_rate_bps":null,"preset":"fast-transfer","role":"desktop"}` |
| `plugins` | `PluginsConfig` | Plugin settings. |  | `{"enabled":false,"max_disk_bytes":67108864,"max_fuel":10000000,"max_memory_bytes":16777216}` |
| `radio` | `RadioConfig` | External radio modem settings. |  | `{"bandwidth_khz":null,"baud":115200,"coding_rate":null,"device":null,"enabled":false,"frequency_hz":null,"kind":"rnode","mtu":255,"region_preset":null,"spreading_factor":null,"tx_power_dbm":null}` |
| `resilience` | `ResilienceConfig` | Resilience settings. |  | `{"contact_plan_id":null,"deep_space_mode":false,"max_rtt_ms":2000}` |
| `routing` | `RoutingConfig` | Routing settings. |  | `{"allow_garlic":false,"allow_relay":false,"default_profile":"direct-multipath","max_hop_count":4}` |
| `secrets` | `SecretsConfig` | Secret handle references. |  | `{"node_key_handle":null,"user_identity_handle":null}` |
| `store_forward` | `StoreForwardConfig` | Store-and-forward location, storage quota, and message expiry settings. |  | `{"location":null,"max_bytes":67108864,"max_entries":4096,"max_sneakernet_bundles":64,"max_sneakernet_bytes":4194304,"message_expiry_secs":2592000}` |
| `telemetry` | `TelemetryConfig` | Telemetry ingest and node-side submission settings. |  | `{"ingest_admin_token_file":null,"ingest_enabled":false,"ingest_listen":"127.0.0.1:4319","ingest_threshold":2,"ingest_window_ms":3600000,"public_submit_url":null}` |
| `version` | `integer` | Schema version (must be `1`). | must be `1`; minimum 0 | `1` |
| `vpn` | `VpnConfig` | VPN settings. |  | `{"dns_mode":"disabled","enabled":false,"exit_node":"","kill_switch":false,"routes":[],"split_tunnel":false}` |

## Defined types

### `ContributionConfig`

Bandwidth shaping and storage contribution preferences.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `download_limit_kbps` | `integer` | Inbound traffic limit in kilobits per second (`0` means unlimited). | range 0-10000000 | `0` |
| `storage_limit_mib` | `integer` | Storage offered to store-and-forward and peer storage in MiB (`0` disables contribution). | range 0-1048576 | `0` |
| `upload_limit_kbps` | `integer` | Outbound traffic limit in kilobits per second (`0` means unlimited). | range 0-10000000 | `0` |

### `CryptoConfig`

Cryptography policy settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `require_post_quantum` | `boolean` | Require post-quantum primitives. |  | `true` |
| `rotation_months` | `integer` | Key rotation interval in months (1-120). | range 1-120 | `12` |
| `suite_floor` | `integer` | Minimum suite ID (non-zero; policy bundles may raise but never lower it). | range 1-65535 | `1` |

### `DnsConfig`

Local DNS stub and forwarding behavior.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `stub_enabled` | `boolean` | Enable the local UDP DNS stub/forwarder. |  | `false` |
| `stub_listen` | `string` | Stub listen address (`host:port` or `ip:port`). | length 3-255 | `127.0.0.1:5353` |
| `upstream` | `string` or `null` | Optional upstream UDP DNS resolver (`host:port` or `ip:port`). | length 3-255 | `null` |

### `DnsMode`

DNS mode for VPN sessions.

| Value | Description |
| --- | --- |
| `disabled` | No tunnel DNS. |
| `local-split` | Local split DNS only. |
| `remote` | Remote tunnel DNS. |

### `MediaConfig`

Media workload settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `max_video_bitrate_bps` | `integer` | Maximum video bitrate in bits per second (100,000-2,000,000). | range 100000-2000000 | `500000` |
| `max_video_fps` | `integer` | Maximum video frames per second (1-5). | range 1-5 | `2` |
| `ptt_enabled` | `boolean` | Enable push-to-talk voice. |  | `false` |
| `video_enabled` | `boolean` | Enable one-way live video. |  | `false` |

### `MeshInterfaceConfig`

One additional declared mesh interface.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `baud` | `integer` | Optional serial baud rate for RNode/KISS interfaces. | minimum 1 | `115200` |
| `device` | `string` or `null` | Optional serial device path for RNode/KISS interfaces. | length 1-255 | `null` |
| `enabled` | `boolean` | Whether the interface is enabled. |  | `true` |
| `kind` | `MeshInterfaceKindConfig` | Interface driver class. | one of: `rnode`, `kiss`, `udp`, `quic`, `lan`, `relay` | `udp` |
| `mtu` | `integer` | Interface payload MTU in bytes (1-4096). | range 1-4096 | `255` |
| `name` | `string` | Operator-visible interface name (1-64 printable bytes, unique). | length 1-64 | `mesh0` |
| `role` | `MeshInterfaceRoleConfig` | Scoped routing role. | one of: `local`, `relay`, `uplink` | `local` |

### `MeshInterfaceKindConfig`

Supported mesh interface driver classes.

| Value | Description |
| --- | --- |
| `rnode` | External `RNode` serial modem. |
| `kiss` | KISS TNC serial modem. |
| `udp` | Direct UDP peer transport. |
| `quic` | Direct QUIC peer transport. |
| `lan` | LAN discovery transport. |
| `relay` | Relay client transport. |

### `MeshInterfaceRoleConfig`

Routing role for one mesh interface.

| Value | Description |
| --- | --- |
| `local` | Local segment only; never relay floods to another local segment. |
| `relay` | Relay traffic for other mesh endpoints. |
| `uplink` | Boundary/uplink toward another network segment. |

### `MessagingConfig`

Automatic live frame transport settings for cross-envelope messaging.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `bridge_radio` | `boolean` | Automatically bridge live radio modem frames when `[radio]` is enabled. |  | `true` |
| `max_frames_per_poll` | `integer` | Maximum outbound frames drained per poll pass (1-1,024). | range 1-1024 | `256` |
| `poll_interval_ms` | `integer` | Transport worker poll interval in milliseconds (1-5,000). | range 1-5000 | `20` |
| `udp_bind` | `string` or `null` | Optional UDP bind address (`host:port` or `ip:port`); `null` uses an automatic ephemeral UDP bind. | length 3-255 | `null` |
| `udp_peer_ids` | `array` | Expected mesh `EndpointId` (32 hex chars) for each `udp_peers` entry. | each item: length 32-32 | `[]` |
| `udp_peers` | `array` | UDP peer endpoints (`host:port`) that receive outbound frames. | each item: length 3-255 | `[]` |

### `NetworkConfig`

Network and discovery settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `allowed_routing_profiles` | `array` | Allowed routing profiles (non-empty, unique). | at least 1 item(s); unique items; each item: one of: `direct-multipath`, `compact-spanning-mesh`, `garlic-mixnet`, `constrained-parcel` | `["direct-multipath"]` |
| `dht_bootstrap` | `array` | DHT bootstrap endpoints (each 1-255 bytes, no control characters). | each item: length 1-255 | `[]` |
| `enable_dht` | `boolean` | Enable DHT discovery (E2+ only). |  | `false` |
| `interfaces` | `array` | Additional mesh interfaces configured alongside the legacy `[radio]` modem. |  | `[]` |
| `listen_port` | `integer` | Local listen port (0 = ephemeral). | range 0-65535 | `4433` |
| `max_peers` | `integer` | Maximum connected peers (1-4096). | range 1-4096 | `64` |

### `NodeConfig`

Node identity and intent preset settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `display_name` | `string` or `null` | Optional display name (1-64 printable bytes, no control characters). | length 1-64 | `null` |
| `link_rate_bps` | `integer` or `null` | Optional measured link rate in bits per second for preset validation (must be non-zero when set). | minimum 1 | `null` |
| `preset` | `PresetName` | Intent preset. | one of: `fast-transfer`, `private-browse`, `anonymous`, `lan-mesh`, `field`, `deep-space` | `fast-transfer` |
| `role` | `NodeRoleName` | Node role. | one of: `desktop`, `headless-relay`, `field-relay`, `appliance`, `ci` | `desktop` |

### `NodeRoleName`

Node role name serialized in TOML.

| Value | Description |
| --- | --- |
| `desktop` | Workstation/personal node. |
| `headless-relay` | Server/relay appliance. |
| `field-relay` | E0 constrained-site relay. |
| `appliance` | Fixed-function managed node. |
| `ci` | Ephemeral test node. |

### `PluginsConfig`

Plugin runtime settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `enabled` | `boolean` | Enable plugin runtime (not available on E0/field-relay). |  | `false` |
| `max_disk_bytes` | `integer` | Maximum plugin disk bytes (non-zero). | minimum 1 | `67108864` |
| `max_fuel` | `integer` | Maximum plugin fuel (non-zero). | minimum 1 | `10000000` |
| `max_memory_bytes` | `integer` | Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes). | range 1-1073741824 | `16777216` |

### `PresetName`

Intent preset name serialized in TOML.

| Value | Description |
| --- | --- |
| `fast-transfer` | Fast transfer. |
| `private-browse` | Private browse. |
| `anonymous` | Anonymous. |
| `lan-mesh` | LAN mesh. |
| `field` | Field E0 preset. |
| `deep-space` | Deep-space preset. |

### `RadioConfig`

External LoRa modem (USB serial `RNode` or KISS TNC) settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `bandwidth_khz` | `integer` or `null` | Channel bandwidth in kHz (required when enabled). | range 1-65535 | `null` |
| `baud` | `integer` | Serial baud rate (non-zero). | minimum 1 | `115200` |
| `coding_rate` | `integer` or `null` | LoRa coding rate denominator (5-8 for 4/5-4/8). | range 5-8 | `null` |
| `device` | `string` or `null` | Serial device path or COM port (required when enabled). | length 1-255 | `null` |
| `enabled` | `boolean` | Enable the external radio modem. |  | `false` |
| `frequency_hz` | `integer` or `null` | Carrier frequency in Hz (required when enabled). | minimum 1 | `null` |
| `kind` | `RadioKind` | Modem serial protocol. | one of: `rnode`, `kiss` | `rnode` |
| `mtu` | `integer` | E0 payload MTU in bytes (1-255). | range 1-255 | `255` |
| `region_preset` | `RadioRegionPreset` or `null` | Optional regional preset used for radio parameters not set explicitly. | one of: `us915`, `eu868`, `au915`, `as923`, `in865`, `kr920` | `null` |
| `spreading_factor` | `integer` or `null` | LoRa spreading factor (7-12). | range 7-12 | `null` |
| `tx_power_dbm` | `integer` or `null` | Transmit power in dBm (-20 to 30). | range -20-30 | `null` |

### `RadioKind`

Radio modem protocol kind.

| Value | Description |
| --- | --- |
| `rnode` | `RNode` firmware serial protocol. |
| `kiss` | KISS TNC serial protocol. |

### `RadioRegionPreset`

Regional LoRa radio presets that supply modem parameters when explicit
frequency/bandwidth/SF/CR/TX-power values are not set.

| Value | Description |
| --- | --- |
| `us915` | United States 902-928 `MHz` ISM band. |
| `eu868` | Europe 863-870 `MHz` SRD band. |
| `au915` | Australia/New Zealand 915-928 `MHz` band. |
| `as923` | Asia-Pacific 923 `MHz` band. |
| `in865` | India 865-867 `MHz` band. |
| `kr920` | Korea 920-923 `MHz` band. |

### `ResilienceConfig`

Resilience and contact-plan settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `contact_plan_id` | `string` or `null` | Active contact-plan identifier (1-128 printable bytes, no control characters). | length 1-128 | `null` |
| `deep_space_mode` | `boolean` | Deep-space/blackout operation mode. |  | `false` |
| `max_rtt_ms` | `integer` | Maximum tolerated RTT in milliseconds (1-600,000). | range 1-600000 | `2000` |

### `RoutingConfig`

Routing policy settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `allow_garlic` | `boolean` | Permit garlic mixnet paths (requires `allow_relay = true`). |  | `false` |
| `allow_relay` | `boolean` | Permit relay paths. |  | `false` |
| `default_profile` | `RoutingProfileName` | Default routing profile. | one of: `direct-multipath`, `compact-spanning-mesh`, `garlic-mixnet`, `constrained-parcel` | `direct-multipath` |
| `max_hop_count` | `integer` | Maximum hop count (1-32). | range 1-32 | `4` |

### `RoutingProfileName`

Routing profile name serialized in TOML.

| Value | Description |
| --- | --- |
| `direct-multipath` | Direct multipath (Profile A). |
| `compact-spanning-mesh` | Compact spanning mesh (Profile B). |
| `garlic-mixnet` | Garlic mixnet (Profile C). |
| `constrained-parcel` | Constrained parcel (Profile D). |

### `SecretRef`

Keystore handle reference (`keystore:<handle>`); config never carries key material.

### `SecretsConfig`

Secret handle references (never key material).

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `node_key_handle` | `SecretRef` or `null` | Node key keystore handle. | length 10-128; pattern `^keystore:[A-Za-z0-9._-]{1,119}$` | `null` |
| `user_identity_handle` | `SecretRef` or `null` | User identity key keystore handle. | length 10-128; pattern `^keystore:[A-Za-z0-9._-]{1,119}$` | `null` |

### `StoreForwardConfig`

Store-and-forward custody location, quota, and message expiry settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `location` | `string` or `null` | Optional store-and-forward storage directory. Relative paths resolve under `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`. | length 1-4096 | `null` |
| `max_bytes` | `integer` | Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`). | range 1-1099511627776 | `67108864` |
| `max_entries` | `integer` | Maximum queued store-and-forward messages (1-1,000,000). | range 1-1000000 | `4096` |
| `max_sneakernet_bundles` | `integer` | Maximum stored sneakernet bundles (1-65,535). | range 1-65535 | `64` |
| `max_sneakernet_bytes` | `integer` | Maximum total sneakernet bundle bytes (1 B to 1 `TiB`). | range 1-1099511627776 | `4194304` |
| `message_expiry_secs` | `integer` | Default message expiry in seconds (1 second to 365 days). | range 1-31536000 | `2592000` |

### `TelemetryConfig`

Telemetry ingest and node-side public submission settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `ingest_admin_token_file` | `string` or `null` | Optional file containing the 64-hex-character ingest admin token. | length 1-4096 | `null` |
| `ingest_enabled` | `boolean` | Start the daemon-owned authenticated public telemetry ingest service. |  | `false` |
| `ingest_listen` | `string` | Ingest bind address (`ip:port` socket address); defaults to loopback. | length 3-255 | `127.0.0.1:4319` |
| `ingest_threshold` | `integer` | Minimum distinct-node cell threshold (2-10,000). | range 2-10000 | `2` |
| `ingest_window_ms` | `integer` | Public aggregation window in milliseconds (1 ms to 24 hours). | range 1-86400000 | `3600000` |
| `public_submit_url` | `string` or `null` | Optional HTTP collector endpoint in `host:port` URL form used by the node-side public telemetry submission client. | length 8-2048 | `null` |

### `VpnConfig`

VPN and tunnel settings.

| Field | Type | Description | Constraints | Default |
| --- | --- | --- | --- | --- |
| `dns_mode` | `DnsMode` | DNS mode. | one of: `disabled`, `local-split`, `remote` | `disabled` |
| `enabled` | `boolean` | Enable VPN workload (not available on E0/field-relay). |  | `false` |
| `exit_node` | `string` | Preferred mesh endpoint identifier (32 lowercase hex characters) to use as the VPN exit node. Empty lets the daemon choose. |  | `` |
| `kill_switch` | `boolean` | Enable kill switch (bound to tunnel liveness). |  | `false` |
| `routes` | `array` | VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters). | each item: length 1-64 | `[]` |
| `split_tunnel` | `boolean` | Enable split tunneling (platform capability-dependent). |  | `false` |

## Validation and cross-field rules

- `version` must be `1`; legacy v0 documents using `crypto.min_suite` or `network.dht` are migrated.
- `routing.allow_garlic = true` requires `routing.allow_relay = true`.
- `vpn.routes` entries must be non-empty CIDR-like `address/prefix` strings; host route programming re-validates them as IPv4/IPv6 CIDRs before running OS commands.
- `messaging.udp_bind` is an optional `host:port` or `ip:port` UDP bind address (`null` disables UDP transport); `messaging.udp_peers` entries are `host:port` addresses and `messaging.udp_peer_ids` must contain one 32-hex-character endpoint id per peer for authenticated sessions. `poll_interval_ms` is 1-5,000 and `max_frames_per_poll` is 1-1,024; messaging transport changes require a netd restart.
- `store_forward.location` is an optional 1-4096 printable-byte directory path; relative paths resolve under the daemon state directory and `null` uses `<state-dir>/workloads/dtn`.
- `store_forward.max_bytes`/`max_sneakernet_bytes` are 1 B-1 TiB, `max_entries` is 1-1,000,000, `max_sneakernet_bundles` is 1-65,535, and `message_expiry_secs` is 1 second-365 days. Location/quota/expiry changes apply live and migrate queued custody to a new location.
- `secrets.node_key_handle` and `secrets.user_identity_handle` must be `keystore:<handle>` references (1-119 handle characters from `A-Z`, `a-z`, `0-9`, `.`, `_`, `-`; total at most 128 bytes). Raw key material is rejected.
- Configuration documents are limited to 1,048,576 bytes and reject unknown keys.
- System config policy layers may only restrict these values (allow-lists, deny-lists, maximum bounds, minimum suite floor).

