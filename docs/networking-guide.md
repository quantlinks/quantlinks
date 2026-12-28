# Networking, routing, and VPN guide

This guide describes how quantlinks selects envelopes, transports packets over
broadband and constrained paths, discovers peers, resolves names, and manages
VPN tunnels and fail-closed network safety.


## Authenticated mesh link sessions

`net-mesh::link` provides the sans-io encrypted link handshake and frame layer
for identity-derived mesh endpoints:

- Initiator and responder exchange chunked hello/accept messages carrying
  ML-DSA-87 identity proofs, an ephemeral ML-KEM-1024 exchange, and random
  nonces. Endpoint IDs are checked against the identity public key before any
  data is accepted, and both sides sign the handshake transcript.
- Handshake messages are split into bounded chunks (1,024-byte payloads, up to
  32 chunks / 16 KiB) and reassembled out of order with duplicate, truncation,
  and consistency checks so they fit constrained mesh packet payloads.
- Directional AES-256-GCM session keys are derived from the ML-KEM shared
  secret and transcript hash. Each encrypted data frame uses an explicit
  sequence number bound into AAD, rejects replay/gaps, and ratchets the
  directional key forward after every successful seal/open.
- `node-daemon::mesh_link::MeshLinkRuntime` now owns daemon-side pending
  handshakes, per-source chunk reassembly, established sessions, ratcheting
  seal/open operations, and bounded diagnostics counters. `DaemonState`
  exposes `mesh_link_initiate`, `mesh_link_receive`, `mesh_link_send`, and
  `mesh_link_status`; handshake chunk frames and encrypted data frames are
  queued through the mesh binding as `Link` packets.
- Daemon startup derives the node signing keypair from unlocked identity
  custody and installs it for mesh link handshakes. The automatic frame
  transport worker routes inbound `Link` handshake/data frames through
  `MeshLinkRuntime`, queues accept replies back onto mesh `Link` packets, and
  buffers bounded decrypted payloads for `DaemonState::drain_mesh_link_data`.
- Outbound handshake hello chunks are retransmitted on a bounded interval and
  pending handshakes time out after bounded attempts; periodic scoped announces
  feed the learned path table, discovered radio peers automatically start link
  setup, and emergency stop stops the frame-transport and radio workers.
- Live mesh attach currently uses the `[radio]` modem. Extra
  `[[network.interfaces]]` entries (`rnode`, `kiss`, `udp`, `quic`, `lan`,
  `relay`; role `local`, `relay`, or `uplink`) are registry-only today and
  must keep `enabled = false`; validation rejects enabled additional
  interfaces until a transport is wired. Regional modem presets are
  selected with `radio.region_preset` (`us915`, `eu868`, `au915`, `as923`,
  `in865`, `kr920`) and explicit fields override preset defaults. Outbound
  queues are bounded per `(interface, next-hop)` neighbour and drain control,
  message, and bulk traffic in priority order so resources yield to messages.

### Fast-path QUIC datagram bridge

`net-fastpath::tun::FastPathTunBridge` binds one `net-vpn` TUN device to an
authenticated QUIC fast-path connection:

- `FastPathTunBridge::new` validates the TUN MTU floor (576–65,535 bytes) and
  session id before any packets move.
- `pump_tun_to_quic_once` reads one TUN IP packet and sends it as an
  authenticated QUIC datagram; it returns `false` when no packet is ready.
- `pump_quic_to_tun_once` receives one authenticated datagram, rejects
  oversized/empty packets, and writes it into TUN.
- Bounded counters track packets sent to QUIC, written to TUN, and oversized
  datagrams rejected; `close` tears down the bridge and device.
- `run_until(connection, stop, max_rounds, poll_interval, on_stats)` drives the
  bridge lifecycle with cooperative stop-flag shutdown, draining ready TUN
  packets each round and polling QUIC datagrams with a bounded timeout while
  reporting stats.

Daemon lifecycle integration (`node-daemon`):

- `DaemonState` exposes `register_fast_path_session`, `update_fast_path_path`,
  `stop_fast_path_session`, `stop_all_fast_path_sessions`,
  `remove_fast_path_session`, `fast_path_sessions`, and
  `run_fast_path_tun_bridge` for authenticated session registration, path
  selection updates, TUN attachment, and cooperative shutdown.
- `run_fast_path_tun_bridge` runs `FastPathTunBridge::run_until` against a
  registered session, records cumulative QUIC/TUN datagram counters into
  session status each round, detaches the TUN marker on exit, and closes the
  TUN device even on loop error.
- `DiagnosticsSnapshot.fast_path_sessions` and the Diagnostics UI Fast-path
  tunnels card report session path, remote address, peer key prefix, TUN
  attachment/MTU, and datagram counters; diagnostics also include a
  `fast-path` subsystem summary (`sessions`, `tun_attached`, and datagram
  totals).
- Emergency stop requests cooperative shutdown of every mapped fast-path
  bridge loop before restoring host network state.

### Fast-path rendezvous and hole punching

`net-fastpath::rendezvous` and `node-daemon::fastpath` compose the direct-versus-relay
workflow:

- `BeginFastPathRendezvous` creates a bounded session exchange (60 s default
  expiry, 300 s maximum) with validated local UDP candidates and an optional
  relay and returns the encoded offer message. Rendezvous messages are
  unauthenticated until the QUIC ML-DSA-87 handshake completes; they are not
  signed offers. Unsafe addresses (unspecified, multicast, broadcast, reserved,
  documentation, or port zero) are rejected.
- `ApplyFastPathRendezvous` applies a peer answer, rejects unsafe peer
  candidates (including loopback unless the exchange is loopback-bound),
  optionally probes peer candidates over UDP (`punch_udp_candidate`, exchanging
  session-bound probe packets), confirms the first responsive direct candidate,
  and selects `direct` when confirmed or `relay` only after a `RelayAllocated`
  message confirms the relay path. Rejected NAT designs are recorded in
  [ADR 0033](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0033-nat-traversal-low-risk-hardening.md).
- `netctl fastpath-rendezvous begin|apply` and the Diagnostics Fast-path tunnels
  card expose the workflow; `register_fast_path_session` and
  `run_fast_path_tun_bridge` attach the authenticated QUIC/TUN session.
- `StartResourceTransfer` and `netctl resource-transfer --to HEX --data TEXT`
  start outbound constrained resource offers using the same resumable resource
  runtime shown in Diagnostics.

Automated WAN discovery and same-socket hole punching are specified in
[ADR 0036](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0036-secure-dht-discovery-and-nat-traversal.md) and target
E2/E3 only. E0/E1 keep parcel, mesh, LAN, configured-peer, and relay
paths; Profile C and F2F darknet keep discovery/relay fallback disabled. Until
those stages ship, coordinating rendezvous offers/answers and relay allocations
remains an explicit operator step over the local API or `netctl`.

## Envelopes and hard cutoffs

| Envelope | Link rate | MTU | RTT | Transport | Key establishment | Discovery |
| --- | --- | --- | --- | --- | --- | --- |
| E0 Constrained | 5 bps–10 kbps | 64–255 B | 2–600 s | Parcel store-and-forward | Off-air ML-KEM/PSK ceremony + symmetric ratchet | DODAG/constrained discovery |
| E1 Narrowband | 10 kbps–1 Mbps | 255–1200 B | 0.2–5 s | Parcel + stream | Session ML-KEM-1024 | DODAG/announce |
| E2 Broadband | 1–100 Mbps | 1200 B | 20 ms–2 s | QUIC | Hybrid PQ | Announce + DHT |
| E3 Fiber | 100 Mbps–10 Gbps | 1200 B (64 KB offload) | <20 ms | QUIC Multipath | Hybrid PQ | DHT + multipath |

Envelope selection happens per path. Hard cutoffs reject impossible
combinations instead of silently degrading:

- QUIC on E0, or links with RTT above 5 s, fail.
- DHT discovery below E2 fails.
- Per-message capability chains below E2 are rejected.
- Interactive/live media and plugin/TUN workloads are rejected at E0.
- Watch and inspect the connected path through `netctl network` or the Network
  surface; transcript pinning binds envelope, suite, suite floor, allowed
  suites, and explicit security state (`FullyPostQuantum` or
  `ClassicalTransportPqEndToEnd`) and rejects silent downgrades.
- Cross-envelope messaging is automatic and live in `netd`: the same message
  model travels as E0 parcel fragments over constrained links and as direct
  stream frames over E1–E3 links, with relays converting at envelope boundaries
  and store-and-forward queues honoring contact windows, configured storage
  location/quota, and message expiry (`[store_forward]`). Send, list, drain
  frames, and ingest/reassemble frames are exposed through the local API, the
  desktop Messages surface, and `netctl`; inbound E0 peers are learned so
  replies automatically use E0 parcels. A background `[messaging]` transport
  worker automatically sends queued frames over UDP (`udp_bind`/`udp_peers`
  with endpoint-pinned `udp_peer_ids` sessions), discovers broadband contacts
  on the local network via periodic LAN UDP announcements on port 9477 with
  authenticated mesh-link handshakes (disabled on field/deep-space presets),
  and bridges enabled RNode/KISS radio modems (`bridge_radio`), so no external
  frame mover is required.
- Wire budgets for E0 per-message and E3 per-flow costs are committed in
  `crates/net-envelope/budgets/baseline.json` and checked by
  `check-wire-budgets` in CI.

## Transport engine

`net-transport-proto` provides a deterministic sans-io session engine over
`noq-proto`:

- Six application planes are separated by ALPN: control, chat, blobs, web,
  media, and VPN datagrams.
- Authentication modes include raw ML-DSA-87 public keys, self-signed X.509
  wrapper, and application-level `did:key` control-stream auth.
- Large PQ flights obey RFC 9000 anti-amplification budgets; constrained
  profiles reduce chain caps and prefer resumption.
- Capability invocations are bound to the TLS exporter and active path.
  Resumption or path migration clears the bound capability so path-A authority
  never persists onto path B without re-evaluation.
- 0-RTT is restricted to idempotent blob range requests only, E2+ only, when
  enabled, never on Profile C/anonymous sessions, with a nonce replay cache.
  Other operations (capability, CRDT, chat, resolver, control) are rejected in
  0-RTT.
- Tuning supports BBR3 with CUBIC fallback, ECN, multipath path counts,
  datagram buffers, and 8–16 MiB constrained/high-BDP stream windows.

### Platform UDP datapaths

`net-transport-io` wraps small documented `unsafe` socket operations:

| Platform | Datapath | Batching/offload | Fallback |
| --- | --- | --- | --- |
| Linux | `sendmsg`/`recvmsg` | `sendmmsg`/`recvmmsg`, UDP GSO/GRO; optional compio `io_uring` capability under feature `compio` | Per-packet syscalls when batching/offload unavailable or rejected |
| Windows | Overlapped `WSASendMsg`/`WSARecvMsg` resolved through `WSAIoctl`, IOCP completion | URO/USO explicitly disabled | Per-packet completion fallback on older Windows |
| macOS/BSD | `sendmsg`/`recvmsg` | Conservative (none) | N/A |

`BulkFlowSet` stripes deterministic chunks across independent sockets/worker
slots; `BufferPool` provides reusable fixed-size buffers; `WorkerPool` provides
per-worker OS threads. Socket buffer tiers are 8 MiB standard, 16 MiB high-BDP,
and 1 MiB constrained. `TokenBucketPacer`, constrained-path window shrinking
(to 64 KiB), sharding, and UDP reactor batches are bounded and deterministic.
`LiveDoqClient` provides DNS-over-QUIC streams with explicit root certificates
and ALPN `doq`.

## Routing profiles and discovery

- **Profile A — Direct/multipath:** direct E2+ paths scored by RTT, loss,
  bandwidth, ECN, and path limits, with relay fallback when direct paths are
  unavailable. Rendezvous uses targeted DHT when E2+, LAN multicast/IBSS for
  LAN mesh, and rejects flat global flooding.
- **Profile B — Compact spanning mesh:** signed soft-state mesh beacons and a
  CRDT/LWW spanning tree with generation high-water marks, expiry pruning,
  cycle-avoiding parent choice, greedy routing, receiver-driven LAN multicast,
  and symmetric-CGNAT parent relay fallback.
- **Profile C — Garlic/onion mixnet:** unidirectional 3-hop tunnels, garlic
  bundling for multiplexed cloves (up to 32 cloves and 256 streams per session),
  ordered per-hop acknowledgements, guard isolation, randomized build delays,
  F2F allowlist darknet mode, and no metadata-leaking fallback (dropped hops
  lose cells instead of leaking metadata). Requires E2+, disables 0-RTT/DHT
  persistence/LAN announce/flat flooding, and makes no cover-traffic or global
  passive-observer resistance claim. Latency policy is telemetry/policy, not an
  SLA.
- **Profile D — Constrained parcel:** hub/leaf DODAG with Trickle timer and PoW
  path requests; see [constrained-guide.md](constrained-guide.md).

DHT records are E2+ only. Mutable records are signed with ML-DSA-87 and strict
monotonic sequence numbers; immutable records are content-addressed. The signed
DHT record and routing-table types in `net-overlay` enforce those limits, but
the live daemon currently discovers peers through LAN announcements, configured
peers, and signed service descriptors; networked DHT discovery is specified in
[ADR 0036](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0036-secure-dht-discovery-and-nat-traversal.md) and is not
yet connected to a daemon transport loop. Namespaced
mutable records use `SHA-384("mutable-key" || namespace || publicKey)` so peer
bindings and signed service catalogs can coexist for one identity. Service
catalogs advertise bounded descriptors (id, kind, label, locator,
publication/expiry) with signature, identity/handle, namespace, and sequence
verification; contact profiles show unexpired verified descriptors. Record
limits: 48-byte keys, 16 KiB DHT values, 128 KiB records, default k=20, find
limit 64, and 32 KiB mesh beacons. Unannounce is a single non-blocking attempt
with timeout (no retry loop), so suspend/standby transitions are never blocked
by in-flight unannounce. F2F darknet sessions authorize only explicit trusted
DIDs.

## Split-DNS resolver

- Local per-peer zones hold canonicalized `A`, `AAAA`, and `TXT` records.
- Per-tunnel scoped resolvers and search domains bind suffix/tunnel ids to
  explicit DoQ upstreams. Tunnel queries never inherit another tunnel's
  resolver and fail closed with no upstream.
- Clearnet resolution uses explicitly configured DoQ upstreams only; there is
  no host-DNS fallback path.
- The local cache is populated only from an off-air ceremony or E1+ sources;
  E0-air cache population is rejected. Cache entries are scoped by tunnel and
  upstream, so split-horizon answers are never returned to another tunnel or
  clearnet lookups. Default cache TTL is 300 s and honors virtual-time expiry.
- `/etc/resolv.conf` (Linux), macOS scoped resolver, or Windows NRPT is owned
  during tunnel lifetime: original content is saved, rendered config writes
  search domains and a local stub nameserver plus DoQ comments, and restore or
  crash repair returns the original. On Linux the systemd unit only exposes the
  exact resolver file and backup path read-write (never all of `/etc`), and the
  package grants `quantlinks` ownership of those two paths.
- `netctl leak-test` or Diagnostics checks kill-switch, route-isolation, and
  resolver scoping, returning per-check results.

## VPN, routes, and kill switch

- TUN platforms: Linux `/dev/net/tun` (requires `CAP_NET_ADMIN`/privilege),
  macOS utun with a 4-byte protocol-family header, and Windows Wintun loaded at
  runtime. Windows requires an architecture-matched `wintun.dll`; native
  packaging validates the PE machine type.
- VPN datagrams use RFC 9221 QUIC datagrams over the `VpnDatagrams` ALPN plane
  with raw ML-DSA-87 auth on E1+, MTU clamped to 576–1400 bytes, and pacing/
  congestion hooks.
- Self-certifying prefixes: IPv6 `0200::/7` derived from public keys, DN42-style
  `172.20.0.0/14` `/27` segments, and `fd00::/8` `/48`–`/64` segments. Prefix
  forwarding requires a verified pq-UCAN `vpn/forward` chain to the group root
  and honors revocation gossip.
- Route isolation rejects default-route overrides/clearing, non-tunnel routes,
  and prefixes outside allowed overlay ranges. Only tunnel/overlay routes may
  be installed; the host default route is preserved.
- `vpn.exit_node` selects the mesh endpoint (32 lowercase hex characters) used
  as the VPN exit node. The value is validated with the rest of the VPN
  configuration, carried in the host network intent and crash-recovery journal,
  and shown in configuration provenance. An empty value lets the daemon choose.
- Kill switch semantics: when enabled and tunnel liveness is up, only tunnel,
  overlay, and loopback traffic is allowed; when down/degraded, only loopback
  is allowed; when disabled, traffic is permitted. State is snapshotted in the
  journal and reconciled after restart.
- Split tunneling is capability-reported honestly: Linux `split-tunnel` build
  feature policy routing, macOS requires Network Extension system-extension
  entitlement/notarization, Windows requires a signed WFP callout driver, and
  unsupported builds report `Unavailable`. Do not assume split tunneling is
  active.
- VPN and TUN workloads are unavailable on E0/field-relay roles.

## Ports, NAT, and troubleshooting

- Node UDP listen port: `network.listen_port` (default `4433`; `0` ephemeral).
- Loopback web admin: `netd --web --web-port 9443` binds `127.0.0.1:9443`.
- Gateway HTTP/3 role: `--gateway-port` default `9443` (UDP).
- Reference update server: `127.0.0.1:8080` (HTTP; put behind TLS proxy).
- Telemetry collector: `127.0.0.1:4318`.

Symmetric CGNAT environments select Profile B mesh CGNAT fallback or Profile A
relay fallback instead of leaking metadata through direct broadcasts. Check
`netctl network`, `netctl peers`, `netctl diagnostics`, and
[troubleshooting.md](troubleshooting.md) for path, auth, and leak failures.
The Diagnostics surface exposes fast-path tunnel, mesh path, and resource
transfer cards alongside link-budget and leak-test results; see
[Using the app](app-guide.md#fast-path-tunnels-mesh-paths-and-resource-transfers)
for what each card reports. Residual privacy risks and non-goals are recorded in
[threat-model.md](threat-model.md).
