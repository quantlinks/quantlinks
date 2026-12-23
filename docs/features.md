# Feature catalog

quantlinks is an early-alpha, post-quantum peer-to-peer network and service
stack. This page maps every implemented feature area to where it is exposed,
its default state, its important restrictions, and the guide that covers it in
detail. The authoritative design specification remains the
architecture whitepaper (`docs/quantlinks-whitepaper.pdf`) and the
[threat model](threat-model.md).

## Status and exposure

The daemon (`netd`), `netctl`, role binaries, and shared desktop/web control
plane are runnable today. Several protocol and storage crates are exercised
through daemon workloads, local API messages, and deterministic test/simulation
harnesses before dedicated end-user screens exist. The table below distinguishes
those surfaces honestly.

| Feature | What it provides | Entry points | Default | Key restrictions | Guide |
| --- | --- | --- | --- | --- | --- |
| Post-quantum crypto suite | ML-KEM-1024, ML-DSA-87, AES-256-GCM, SHA-384/512, HKDF-SHA384; suite lifecycle | `net-crypto`, daemon status/suite | Suite v1 active | No classical-only wire fallback; suite floor can only rise | [Identity guide](identity-guide.md), [Policy](policy.md) |
| Identity and custody | `did:key` identities, node/user keys, passphrase unlock, software-keystore fallback, recovery shares | `netd`, `quantlinks-identity`, net-keystore | Node key bootstrap | Software-held keys are extractable while unlocked; no hardware-backed PQ signing claim | [Identity guide](identity-guide.md) |
| Capabilities and delegation | pq-UCAN attenuation, leases, time confidence, revocation epochs, E0/E1/E2+ carriage; persisted pending-delegation inbox with public enqueue/list/revoke API and CLI | UI Peers & Requests, `netctl requests`, `enqueue-delegation`, `revoke-delegation` | Pending delegations require review | Chain depth ≤ 8; raw tokens never displayed; pending inbox bounded to 256 persisted records | [Identity guide](identity-guide.md) |
| Configuration and policy | Layered TOML config, signed restrict-only system policy and deployment bundles, provenance, plan/apply | UI Settings/Network, `netctl config/policy/crypto/resilience` | Compiled defaults | Child layers may only restrict; stale generations fail | [Configuration guide](configuration-guide.md), [Settings reference](settings-reference.md) |
| Transport and envelopes | Per-path E0–E3 envelope selection, hard cutoffs, wire budgets, transcript pinning, QUIC multipath, platform UDP datapaths | `net-transport-proto`, `net-transport-io`, `net-envelope` | Role/config dependent | QUIC rejected on E0; DHT below E2; 0-RTT only idempotent blob ranges on E2+ | [Networking guide](networking-guide.md) |
| Discovery and overlay | Kademlia DHT, signed peer bindings, rendezvous; Profiles A–D (multipath, mesh, garlic, parcel) | `net-overlay`, daemon workloads | Direct/multipath | Profile C requires E2+, disables metadata-leaking fallbacks; no cover-traffic claim | [Networking guide](networking-guide.md), [Threat model](threat-model.md) |
| Constrained E0 and radio | Parcel framing, SCHC header, off-air ceremony/ratchet, DODAG/Trickle, PoW path requests, custody, sneakernet, live USB-serial RNode/KISS modem attachment and `netctl radio status`, plus AX.25/serial/BLE/Pipe drivers | `net-constrained`, `net-air`, `net-air-iface`, `net-parcel`, `node-daemon`, `netctl`, `quantlinks-propagation` | Disabled until configured | E0/field operation requires signed spectrum policy; USB serial only (no BLE/Meshtastic); radio changes require restart; no TUN/plugins/live media at E0 | [Constrained guide](constrained-guide.md), [Radio hardware guide](radio-hardware.md) |
| Delay-tolerant networking | Signed contact plans, DSN/LunaNet import, bundles, custody transfer, earliest delivery, deep-space invariants, automatic cross-envelope E0 parcel/E1–E3 stream messaging, configurable store-and-forward location/quota/expiry, live daemon `SendMessage`/`ListMessages`/`TransmitMessages`/`IngestMessageFrames` APIs, automatic UDP/radio frame transport worker, Connect Messages composer/inbox, `netctl` message client | `net-dtn`, daemon `dtn-custody` workload + live message runtime + frame transport worker, UI Connect/Resilience/Settings, `netctl`, `[store_forward]`/`[messaging]` config | No contact plan; store-and-forward enabled with 64 MiB/30-day defaults | TAI time and lease/revocation checks fail closed; expired messages dropped; quotas enforced; E0 inbound UTF-8 text bodies for live API | [Constrained guide](constrained-guide.md), [Using the app](app-guide.md) |
| Mesh links and fast paths | Identity-native mesh link handshake/sessions with retransmission/timeouts, learned mesh path table, daemon `MeshLinkRuntime`, periodic scoped announces, multi-interface (`[radio]` + `[[network.interfaces]]`) configuration, regional radio presets, automatic discovery/link setup, role-scoped per-neighbour priority queues, airtime-gated radio send, resumable constrained resource transfers with public API/CLI, fast-path QUIC/TUN bridge, daemon rendezvous with bounded UDP hole-punching/relay fallback, diagnostics cards | `net-mesh`, `net-fastpath`, `node-daemon`, UI Diagnostics/Network settings, `netctl diagnostics/radio status/resource-transfer/fastpath-rendezvous` | Depends on configured links/interfaces | Radio parameter changes require restart; E0 links refuse TUN/QUIC; live board validation is author-run hardware evidence | [Networking guide](networking-guide.md), [Using the app](app-guide.md#diagnostics-and-maintenance) |
| Resilience | Link adaptation, FEC/erasure, NACK-only ARQ, make-before-break path changes, contact/deep-space modes | `net-resilience` | Best effort | No keepalive or RTT-bound timers in contact-aware/deep-space modes | [Constrained guide](constrained-guide.md) |
| Resolver and DNS | Split DNS, per-peer zones, per-tunnel scoped resolvers/search domains, explicit DoQ upstreams, resolv.conf/NRPT ownership | `net-resolver`, daemon leak test | Host resolver untouched until tunnel | No host DNS fallback; E0 air cache population forbidden | [Networking guide](networking-guide.md) |
| VPN and kill switch | TUN abstraction, QUIC datagram VPN, prefix authorization, route isolation, kill switch, journaled restore | `net-vpn`, daemon `tun-vpn`, UI Network | VPN disabled; kill switch policy default-on when VPN profiles use it | Not available on E0/field-relay; split tunneling is platform-dependent | [Networking guide](networking-guide.md) |
| Verified blobs and transfers | SHA-384 Merkle streaming, resumable downloads, quotas/LRU/GC, compression manifests, blob tickets | `net-blobs`, UI Transfers/workloads | Store quota-driven | Chunk-aligned range requests; bounded object/compression sizes | [Content guide](content-guide.md) |
| CRDT sync and rooms | Loro primary, Automerge/Yrs adapters, signed event logs, projection, snapshots/checkpoints, delta sync, receipts | `net-sync`, daemon `sync-room` workload | Workload runs for desktop roles | Shared UI currently reports workload/status/events rather than a full chat composer | [Content guide](content-guide.md) |
| Decentralized web and `p2p://` | Signed site manifests, Merkle assets, local gateway HTTP/3, aliases, dynamic tables, E0 parcel bundles | `net-web`, `quantlinks-gateway`, UI Sites | Site gateway workload on desktop roles | Sites not served on E0/field-relay; manifests and bundles are size-bounded | [Content guide](content-guide.md) |
| Media | Push-to-talk half-duplex voice, one-way live video, async voice/video notes, playout buffer, quality harness | `net-media`, UI Media, `media-engine` workload | PTT/video disabled | Live media rejected at E0; configured FPS/bitrate bounds; no full-duplex claim at high RTT | [Content guide](content-guide.md) |
| Plugins | Signed Wasmtime Component Model manifests, bound tokens, deny-by-default WASI sandbox, fuel/memory/disk accounting, IPC | `net-plugins`, UI Plugins, `plugin-host` workload | Disabled | Not available on E0/field-relay/headless-relay; resource caps enforced | [Plugins guide](plugins-guide.md) |
| Workload supervision | Lifecycle state machine, restart backoff and crash-loop cap, health monitoring, resource governors, emergency stop | `net-supervisor`, UI workloads/Network | Role workloads registered at boot | Failed workloads retain terminal cause; emergency stop is idempotent | [Programs](programs.md), [Operator guide](operator-guide.md) |
| Signed updates and release tooling | ML-DSA-87 + LMS/XMSS manifests, anti-rollback counters, A/B slots with health rollback, SBOM/provenance, offline key-index ledger | `net-update`, `net-release`, UI Diagnostics, `quantlinks-update-server` | Update control plane unconfigured until trust root passed | Signing keys never enter the daemon; counter state must persist | [Update signing](update-signing.md), [Release engineering](release-engineering.md) |
| Observability and support | qlog, metrics, OTLP export, redaction pipeline, review-before-write support bundles, diagnostics dashboard, probes, telemetry consent grant/revoke, embedded/standalone telemetry ingest status and config/CLI, bounded export queue with purge-on-revoke, rotating unlinkable enrollment and node-side public submission client, private support-inbox invites/readers/bundles, `ShareSupportBundle`/`SubmitSupportSubmission` and CLI share/submit flows, agent-read envelope, collector and support-sharing runbooks | `net-obs`, UI Diagnostics, `quantlinks-telemetry-collector`, `quantlinks-telemetry-ingest`, `netctl telemetry/support-inbox`, `[telemetry]` config | Telemetry disabled | Redaction is best-effort; bundles require review, reviewer id, digest, confirmation; bundle content is untrusted and never authorizes tool calls; ingest stays loopback/private behind TLS proxy or authenticated tunnel | [Observability guide](observability-guide.md), [Telemetry collector runbook](runbooks/telemetry-collector.md), [Support sharing runbook](runbooks/support-sharing.md) |
| Verification and conformance | Published CC BY 4.0 vectors, `quantlinks-verify`, property/Kani/fuzz/sanitizer/soak lanes | `quantlinks-verify`, `scripts/lint.sh`, `scripts/verify/*` | Local/scheduled gates | Some hardware measurements are author-run metadata, not universal thresholds | [Verification](verification.md) |

## Use-case walkthroughs

Goal-oriented guides for each headline use case live in [use-cases.md](use-cases.md),
with multi-node radio setup in [mesh-network-guide.md](mesh-network-guide.md).

## Intents and presets

Six presets select envelope, routing, media mode, and rejection rules:
Fast transfer, Private browse, Anonymous, LAN mesh, Field, and Deep space.
Each preset exposes a protection statement and an exposure statement in the UI
and `netctl` plan output. Presets are policy-constrained and cannot be loosened
by a child layer. See [policy.md](policy.md) for cutoffs and
[configuration-guide.md](configuration-guide.md) for plan/apply behavior.

## What the shared control plane exposes

The desktop/web control plane surfaces Overview, Connect (presets, Messages
composer/history), Peers & Requests, Transfers, Sites, Media, Plugins, Network,
Policy, Resilience, Diagnostics (including telemetry consent, telemetry ingest,
support inbox, fast-path tunnels, mesh paths, resource transfers, radio modem),
Settings, and Docs. Every configuration mutation is staged as a plan, shows a
typed diff and blast-radius summary, and requires an explicit confirmation
before apply. Settings are generated from the configuration schema and only
stage values into the Network draft; see the [Using the app](app-guide.md)
walkthrough, the [in-app control-plane guide](../crates/net-ui/web/docs/ui-guide.md),
and the [Settings reference](settings-reference.md).

## Current boundaries

- The project is alpha software and has not undergone independent external
  security review. Treat all claims as engineering evidence, not certifications.
- Profile C garlic routing has documented anonymity and latency residuals; it
  does not claim cover traffic or resistance to a global passive observer.
- Mobile UI, cover-traffic research, and full-duplex real-time conversation at
  deep-space RTT are explicitly not provided. See
  [limits.md](limits.md) for the consolidated restriction list.
- Security reporting and supported-version policy are in the
  [security policy](../SECURITY.md); residual risks are tracked in the
  [threat model](threat-model.md).
