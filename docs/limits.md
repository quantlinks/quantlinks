# Limits and restrictions

This page consolidates hard limits, cutoffs, and explicit non-goals across the
stack. Values marked configurable are in the
[Settings reference](settings-reference.md) and generated
[configuration reference](config-reference.md).

## Role and surface restrictions

| Role | Allowed surfaces | Identity | Workloads |
| --- | --- | --- | --- |
| `desktop` | Local API, web admin, user identity, TUN/VPN, plugins, site backend, media, relay, E0 parcel, broadband, persistent identity | Node key + user key | control-plane, site-gateway, blob-store, sync-room, media-engine, plugin-host, dtn-custody, relay-core, tun-vpn |
| `headless-relay` | Local API, web admin, TUN/VPN, relay, E0 parcel, broadband, persistent identity | Node key | control-plane, dtn-custody, relay-core, tun-vpn |
| `appliance` | Same surface set as headless-relay | Node key | Same registered role set as headless-relay |
| `field-relay` | Local API, E0 parcel, persistent identity | Node key | control-plane, dtn-custody |
| `ci` | Local API | None persisted | control-plane |

- Field relay/E0/constrained-parcel requires a signed spectrum policy with
  non-zero allowed duty cycle; missing/invalid policy fails closed.
- Plugins, media, site backend, and user identity are refused on field-relay;
  headless-relay/appliance refuse plugin, media, and site-backend surfaces.
- Web admin is disabled by default; when enabled it binds loopback only with
  strict CSP, Host/Origin checks, no cookies, and a per-launch bearer token.
- Local IPC endpoints are user-scoped sockets/Named Pipes with peer credential
  validation. The renderer and plugins never receive raw keys or tokens.

## Envelope, media, and operations cutoffs

- QUIC on E0 is rejected; links with RTT > 5 s are rejected; DHT below E2 is
  rejected; per-message capability chains below E2 are rejected.
- Automated DHT discovery, same-socket hole punching, and live relay fallback
  are E2/E3 only. E0/E1 use parcel, mesh, LAN, configured-peer, and relay paths;
  Profile C and F2F darknet keep DHT persistence/announce and relay fallback
  disabled. See
  [ADR 0036](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0036-secure-dht-discovery-and-nat-traversal.md).
- Live interactive media and plugin/TUN workloads are rejected at E0; async
  parcel-budgeted media notes are accepted at E0.
- Profile C requires E2+, disables 0-RTT, DHT persistence, LAN announce,
  targeted DHT announce, and flat flooding. No cover traffic, mixing, or
  padding schedule is applied; global passive-observer resistance and
  latency/throughput SLAs are not claimed.
- F2F darknet authorizes only explicit trusted DIDs; trust between friends is
  out of scope for anonymity guarantees.
- 0-RTT is limited to idempotent blob range requests on E2+ when enabled, never
  on Profile C/anonymous sessions, with replay nonces.
- Emergency stop on an empty transmit queue completes successfully; identity
  and regulatory ledgers are preserved.
- Hardware radio availability is required for live interfaces (optional
  `hardware` feature); hardware tests/measurements are not universal thresholds.
- Mobile UI, cover-traffic/mix research, relay deployment tooling, and
  full-duplex conversation at lunar RTT are out of scope. Android/constrained
  devices interoperate through the same `SendMessage`/`IngestMessageFrames`
  local API, frame transport, and `netctl` client surface described in the
  constrained guide, but no native Android app is bundled in this repository.

## Configuration and policy limits

- Max configuration document size: 1,048,576 bytes. Unknown keys rejected.
- Max config policy document size: 1,048,576 bytes.
- `version` must be `1`; legacy v0 migration supports `crypto.min_suite` and
  `network.dht`.
- `node.display_name`: 1–64 printable bytes, no control chars.
- `node.link_rate_bps`: non-zero when set.
- `network.max_peers`: 1–4096. `network.listen_port`: u16 (`0` ephemeral).
- `network.dht_bootstrap` entries: 1–255 bytes, no control chars.
- `network.allowed_routing_profiles`: non-empty, unique.
- `network.interfaces`: ≤16 entries; unique printable names 1–64 bytes; MTU
  1–4096; RNode/KISS entries require a non-zero baud. Extra entries are
  currently registry-only and must keep `enabled = false`; live attach remains
  `[radio]`. Validation rejects enabled additional interfaces.
- `radio.region_preset`: optional `us915`, `eu868`, `au915`, `as923`, `in865`,
  or `kr920`; enabled radio requires a device plus explicit parameters or a
  preset. Radio config changes require restart.
- `telemetry.ingest_listen`: `ip:port` socket address, 3–255 bytes;
  `ingest_window_ms` 1 ms–24 h; `ingest_threshold` 2–10,000;
  `ingest_enabled` requires `ingest_admin_token_file` (64 hex chars);
  `public_submit_url` must be `http://` and ≤2,048 bytes. Telemetry config
  changes require restart.
- Mesh per-neighbour queues: ≤64 transmissions per neighbour/interface and ≤512
  total; control, message, and bulk traffic drain in priority order.
- Support sharing: packages ≤16 MiB, one-time grants, invite TTL ≤30 days;
  support reader scopes are `list`, `read`, `respond`, and `delete`.
- `crypto.suite_floor`: non-zero; `crypto.rotation_months`: 1–120.
- `routing.max_hop_count`: 1–32; `routing.allow_garlic` requires `allow_relay`.
- `vpn.routes`: entries 1–64 bytes, CIDR-like; host command programming
  re-validates strict IPv4/IPv6 CIDR prefixes and rejects whitespace/control
  characters before spawning commands.
- `media.max_video_fps`: 1–5; `media.max_video_bitrate_bps`: 100,000–2,000,000.
- `plugins.max_memory_bytes`: 1 byte–1 GiB; `max_fuel` and `max_disk_bytes`
  non-zero (plugin API hard cap fuel 10,000,000,000).
- `resilience.contact_plan_id`: 1–128 printable bytes; `max_rtt_ms`:
  1–600,000.
- `messaging.udp_bind`: optional `host:port`/`ip:port` (3–255 bytes);
  `messaging.udp_peers`: each 3–255 bytes; `messaging.udp_peer_ids`: one
  32-hex-character mesh endpoint id per peer; `poll_interval_ms`: 1–5,000;
  `max_frames_per_poll`: 1–1,024. UDP wire frames are sealed and authenticated
  through mesh link sessions bound to the configured peer endpoint id; plaintext
  frame wire payloads are rejected.
- `store_forward.location`: optional 1–4,096 printable bytes; `max_bytes` and
  `max_sneakernet_bytes`: 1 B–1 TiB; `max_entries`: 1–1,000,000;
  `max_sneakernet_bundles`: 1–65,535; `message_expiry_secs`: 1 second–365 days.
- Cross-envelope E0 fragments carry a 37-byte header over a 231-byte parcel
  payload budget (194-byte body chunks); reassembly is bounded by configured
  store-and-forward message/byte limits, at most 4,096 fragments per message,
  and a 32-byte per-fragment metadata charge against the byte quota. E0–E3
  relay conversion requires
  matching endpoint handles and a valid route/contact window; expired messages
  are dropped rather than delivered late.
- `secrets.*`: `keystore:<handle>`, total 10–128 chars, handle 1–119 chars from
  `A-Z a-z 0-9 . _ -`; raw key material rejected.
- Signed policy bundle max size: 1,048,576 bytes; `version = 1`, non-empty
  `bundle_id`, non-empty list entries, duty cycle ≤1000 permille, non-zero dwell
  time/channel width, `suite_floor` non-zero. Child policy may only restrict.

## API, state, and update limits

- API log tail max lines: 1,000 (daemon retains up to 4,096 in-memory log
  lines).
- Signed update manifest JSON: ≤1,048,576 bytes; inline/local artifact:
  ≤64 MiB; artifact path string ≤4,096 bytes; allowlisted source URL
  ≤2,048 bytes.
- Update source URLs are restricted to the configured allowlist base; traversal,
  query/fragment tricks, and oversized payloads fail closed. Slots activate only
  after health checks and roll back on failure; monotonic counter and state-key
  live outside replaceable slots and must be durable/backed up.
- Support bundle artifacts: ≤4 MiB each; prepare preview must reach
  `ready_for_approval`; write requires reviewer, matching digest, idempotency
  key, confirmation; output under `<state-dir>/support-bundles/`.
- Update server default root `dist/update`, listen `127.0.0.1:8080`; telemetry
  collector default listen `127.0.0.1:4318`, body limit default 1 MiB, headers
  ≤16 KiB. Update server is HTTP/static-only (use TLS reverse proxy).

## Identity, capabilities, and custody limits

- Max pq-UCAN chain depth: 8; token id 48 bytes; invocation nonce 16 bytes;
  session/TLS binding 48 bytes; revocation bundles max age 90 days; E0 grant
  handle 8 bytes + 8-byte HMAC tag (key ≥32 bytes).
- System suite overlap window default: 24 months.
- Keystore: user passphrase minimum 8 chars; default user session TTL 15 min;
  default idle re-lock 5 min. Software keys are not hardware-protected.
- Admin session scopes: `session:read`, `session:config`, `session:workload`,
  `session:emergency`; bearer token 32 random bytes (64 hex chars), session
  file mode 0600.
- Identity/recovery tooling never prints key material.

## Storage, content, and media limits

- Blob chunks: 16 KiB; groups: 16 chunks (256 KiB); max 1,048,576 chunks.
  Range requests must be chunk-aligned; minimum request is one chunk.
- Compression: manifest ≤1 MiB; decompressed size ≤256 MiB; default frame size
  256 KiB.
- Site manifest: ≤1 MiB; ≤4,096 assets; ≤256 codecs; ≤256 tables. Site bundle
  ≤16 MiB (compressed also ≤16 MiB). P2P site hash 48 bytes.
- Media frame payload ≤1,200 bytes; frame overhead 25 bytes (9-byte header +
  16-byte tag); media bundle ≤256 KiB; ≤256 symbols; transcript ≤4,096 bytes;
  thumbnail ≤16 KiB; codec id/language ≤32 bytes; capture samples ≤4,096;
  portable codec input ≤1 MiB.
- Plugin manifest ≤1 MiB; resources 1–64; host channel queue 64; host chat
  message ≤4,096 bytes.

## Constrained, airtime, and DTN limits

- External radio support is USB serial RNode or KISS modem firmware only; BLE
  GATT, stock Meshtastic firmware, and custom quantlinks board firmware are not
  supported. RNode/KISS provide no end-to-end delivery acknowledgement; a
  modem write is not proof of delivery. Radio parameter changes require a
  `netd` restart.

- E0 MTU 255 bytes; parcel overhead 24 bytes (6-byte header, 2-byte counter,
  16-byte tag) or 6-byte SCHC header; no truncated tag. Parcel payload cap is
  bounded by MTU/overhead (≤231 bytes on standard framing); parcel message
  payload API limit 4,096 bytes; sequence window 128.
- Air ratchet default rekey interval 1,024 parcels (max 65,535).
- Fountain symbols: payload 128–256 bytes, max 256 source symbols; message id
  16 bytes; max PoW attempts 1,000,000; path cache TTL default 300,000 ms.
- Airtime ledger rolling window default 3,600,000 ms; default max frame 255
  bytes; max snapshot records 65,536; fragmentation max 1,024 fragments,
  fragment payload ≤4,096 bytes, reassembled ≤1 MiB.
- DTN bundle payload ≤64 KiB; deep-space lunar reference max down 10 Mbps, up
  1 Mbps, contact hours ≤12, 14-day blackout; replay window bounded.
- Wire budgets baseline `crates/net-envelope/budgets/baseline.json`; CI fails on
  declared cost increases.

## Threat model and reporting

Residual risks, non-claims, and attack-surface notes are in
[threat-model.md](threat-model.md). Vulnerability reporting and disclosure
policy are in the [security policy](../SECURITY.md).
