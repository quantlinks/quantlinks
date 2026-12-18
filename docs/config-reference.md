# quantlinks configuration reference

Generated from `ConfigDocument::json_schema()` (`crates/net-config`).

Schema version: `1`.

Root type: `ConfigDocument`.

Complete declarative configuration document.

## Top-level fields

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `crypto` | `CryptoConfig` | Crypto settings. | `{"require_post_quantum":true,"rotation_months":12,"suite_floor":1}` |
| `media` | `MediaConfig` | Media settings. | `{"max_video_bitrate_bps":500000,"max_video_fps":2,"ptt_enabled":false,"video_enabled":false}` |
| `network` | `NetworkConfig` | Network settings. | `{"allowed_routing_profiles":["direct-multipath"],"dht_bootstrap":[],"enable_dht":false,"listen_port":4433,"max_peers":64}` |
| `node` | `NodeConfig` | Node settings. | `{"display_name":null,"link_rate_bps":null,"preset":"fast-transfer","role":"desktop"}` |
| `plugins` | `PluginsConfig` | Plugin settings. | `{"enabled":false,"max_disk_bytes":67108864,"max_fuel":10000000,"max_memory_bytes":16777216}` |
| `resilience` | `ResilienceConfig` | Resilience settings. | `{"contact_plan_id":null,"deep_space_mode":false,"max_rtt_ms":2000}` |
| `routing` | `RoutingConfig` | Routing settings. | `{"allow_garlic":false,"allow_relay":false,"default_profile":"direct-multipath","max_hop_count":4}` |
| `secrets` | `SecretsConfig` | Secret handle references. | `{"node_key_handle":null,"user_identity_handle":null}` |
| `version` | `integer` | Schema version. | `0` |
| `vpn` | `VpnConfig` | VPN settings. | `{"dns_mode":"disabled","enabled":false,"kill_switch":false,"routes":[],"split_tunnel":false}` |

## Defined types

### `CryptoConfig`

Cryptography policy settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `require_post_quantum` | `boolean` | Require post-quantum primitives. | `true` |
| `rotation_months` | `integer` | Key rotation interval in months. | `12` |
| `suite_floor` | `integer` | Minimum suite ID. | `1` |

### `DnsMode`

DNS mode for VPN sessions.

### `MediaConfig`

Media workload settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `max_video_bitrate_bps` | `integer` | Maximum video bitrate in bits per second. | `500000` |
| `max_video_fps` | `integer` | Maximum video frames per second. | `2` |
| `ptt_enabled` | `boolean` | Enable push-to-talk voice. | `false` |
| `video_enabled` | `boolean` | Enable one-way live video. | `false` |

### `NetworkConfig`

Network and discovery settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `allowed_routing_profiles` | `array` | Allowed routing profiles. | `["direct-multipath"]` |
| `dht_bootstrap` | `array` | DHT bootstrap endpoints. | `[]` |
| `enable_dht` | `boolean` | Enable DHT discovery. | `false` |
| `listen_port` | `integer` | Local listen port (0 = ephemeral). | `4433` |
| `max_peers` | `integer` | Maximum connected peers. | `64` |

### `NodeConfig`

Node identity and intent preset settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `display_name` | `string` or `null` | Optional display name. | `null` |
| `link_rate_bps` | `integer` or `null` | Optional measured link rate for preset validation. | `null` |
| `preset` | `PresetName` | Intent preset. | `fast-transfer` |
| `role` | `NodeRoleName` | Node role. | `desktop` |

### `NodeRoleName`

Node role name serialized in TOML.

### `PluginsConfig`

Plugin runtime settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `enabled` | `boolean` | Enable plugin runtime. | `false` |
| `max_disk_bytes` | `integer` | Maximum plugin disk bytes. | `67108864` |
| `max_fuel` | `integer` | Maximum plugin fuel. | `10000000` |
| `max_memory_bytes` | `integer` | Maximum plugin memory bytes. | `16777216` |

### `PresetName`

Intent preset name serialized in TOML.

### `ResilienceConfig`

Resilience and contact-plan settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `contact_plan_id` | `string` or `null` | Active contact-plan identifier. | `null` |
| `deep_space_mode` | `boolean` | Deep-space/blackout operation mode. | `false` |
| `max_rtt_ms` | `integer` | Maximum tolerated RTT in milliseconds. | `2000` |

### `RoutingConfig`

Routing policy settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `allow_garlic` | `boolean` | Permit garlic mixnet paths. | `false` |
| `allow_relay` | `boolean` | Permit relay paths. | `false` |
| `default_profile` | `RoutingProfileName` | Default routing profile. | `direct-multipath` |
| `max_hop_count` | `integer` | Maximum hop count. | `4` |

### `RoutingProfileName`

Routing profile name serialized in TOML.

### `SecretRef`

Keystore handle reference; config never carries key material.

### `SecretsConfig`

Secret handle references (never key material).

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `node_key_handle` | `SecretRef` or `null` | Node key keystore handle. | `null` |
| `user_identity_handle` | `SecretRef` or `null` | User identity key keystore handle. | `null` |

### `VpnConfig`

VPN and tunnel settings.

| Field | Type | Description | Default |
| --- | --- | --- | --- |
| `dns_mode` | `DnsMode` | DNS mode. | `disabled` |
| `enabled` | `boolean` | Enable VPN workload. | `false` |
| `kill_switch` | `boolean` | Enable kill switch. | `false` |
| `routes` | `array` | VPN route prefixes. | `[]` |
| `split_tunnel` | `boolean` | Enable split tunneling. | `false` |

