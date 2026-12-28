# Capabilities

quantlinks is a post-quantum peer-to-peer network and service stack. You use
one identity to chat, share files, host sites, run a private VPN, offer
sandboxed services, and make voice or video calls over whatever links are
available — from fiber and Wi-Fi down to slow radio and store-and-forward
links.

This page lists what you can do, where to find each feature in the app, what it
needs, and its practical limits. For a competitor chart and features matrix,
see [How quantlinks compares](comparison.md). For step-by-step instructions
start with [Using the app](app-guide.md); for architecture and design
authority see the whitepaper (`docs/quantlinks-whitepaper.pdf`).

## At a glance

| I want to… | Open in the app | What you need | Good to know | Learn more |
| --- | --- | --- | --- | --- |
| Chat with a peer | **Messages** | A contact's pairing link and at least one path or relay | Messages use store-and-forward when no direct path exists; each message expires according to your store-and-forward settings | [Using the app](app-guide.md#send-and-read-messages), [Content guidance](content-guide.md) |
| Share a file | **Messages**, **Transfers** | A peer contact and available storage quota | Large files use chunked, resumable transfer; progress and failures appear in **Transfers** and **Diagnostics** | [File transfer use case](use-cases/file-transfer.md) |
| Turn on the VPN | **Overview** (VPN controls), **Network** | Desktop role and a platform TUN driver | Split tunneling depends on the host platform; VPN is unavailable on E0/field-relay roles | [Private group VPN](use-cases/private-group-vpn.md), [Networking guide](networking-guide.md) |
| Host a site | **Sites** | Desktop role and the site gateway | Sites are content-addressed and readable through `p2p://` links; not served on E0/field-relay roles | [Decentralized web](use-cases/decentralized-web.md) |
| Run sandboxed services | **Plugins** | Desktop role and a signed plugin manifest | Plugins run deny-by-default with memory, fuel, and disk limits; unavailable on headless or field roles | [Plugins guide](plugins-guide.md) |
| Call with voice or video | **Media** | Desktop role and a media-capable link | Push-to-talk and one-way video are bounded; live media is not carried over E0 radio | [Voice and video](use-cases/voice-and-video.md) |
| Use a slow radio link | **Resilience**, **Diagnostics** | Configured radio interface and signed spectrum policy | Airtime, duty cycle, and message expiry are enforced; VPN, plugins, and live media are not available at E0 | [Constrained and delay-tolerant operation](constrained-guide.md), [Radio hardware](radio-hardware.md) |
| Review and repair a node | **Diagnostics** | Local management session | Diagnostics, doctor, leak test, logs, and support bundles are read-only unless you confirm a repair or write | [Observability guide](observability-guide.md), [Troubleshooting](troubleshooting.md) |

## Identity and trust

- **One post-quantum identity** (ML-KEM-1024, ML-DSA-87, AES-256-GCM,
  SHA-384/512, HKDF-SHA384) is created and kept by the daemon in the OS
  keystore, with a protected file fallback when no OS keystore is available.
- **Capabilities** let you delegate a specific action (read files, send media,
  write a site) for a limited time. Every request shows what is being granted,
  for which resource, and for how long before you approve it.
- **Pairing links and QR codes** carry a contact address; verification is a
  local reminder and grants no extra authority.
- **Recovery** uses social recovery shares for the user identity key.

Learn more in the [Identity guide](identity-guide.md).

## Sending and receiving

- **Envelopes** choose the transport for each path. Broadband paths use
  authenticated QUIC streams; constrained paths use small store-and-forward
  parcels. The daemon picks the envelope automatically and reports which one
  was used.
- **Delay-tolerant messaging** keeps messages in durable custody and retries
  across links, including store-and-forward and sneakernet. You can set the
  storage location, quota, and message expiry.
- **Presets** match common goals: Fast transfer, Private browse, Anonymous,
  LAN mesh, Field, and Deep space. A preset only sets policy-constrained
  defaults; you review a plan and confirm before anything is applied.
- **Resilience** adapts to lossy links with FEC, retransmission, and
  make-before-break path changes. Deep-space and contact-plan modes avoid
  assumptions about round-trip time.

See [Networking guide](networking-guide.md), [Configuration guide](configuration-guide.md),
and [Policy and envelopes](policy.md).

## Network, DNS, and VPN

- **Contact and service discovery** uses signed peer bindings and signed service
  descriptors advertised in each contact's profile (chat, file transfer, hosted
  share links, media, VPN, and plugin services). Local peers are found through
  LAN discovery and configured peers; bounded fast-path rendezvous is
  coordinated through the local API/CLI. Automated private DHT discovery,
  same-socket hole punching, and live relay allocation target E2/E3 and are
  specified in
  [ADR 0036](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0036-secure-dht-discovery-and-nat-traversal.md); E0/E1
  keep their parcel, mesh, and relay paths.
- **VPN** provides a TUN device over authenticated QUIC datagrams with route
  isolation, a kill switch bound to tunnel liveness, and journaled host
  restoration after a crash.
- **DNS** supports split DNS, per-peer zones, per-tunnel scoped resolvers, and
  explicit upstreams. The host resolver stays untouched until a tunnel is
  active, and the leak test checks that resolution stays on the intended path.
- **Host firewall and routes** are only programmed while the VPN is enabled
  and are restored on stop.

See [Networking guide](networking-guide.md) and the
[Private group VPN use case](use-cases/private-group-vpn.md).

## Content, sync, and media

- **Verified blobs and transfers** use SHA-384 Merkle streaming, resumable
  ranges, and quota-driven garbage collection.
- **Sites and `p2p://` links** serve signed site manifests and assets through a
  local gateway with aliases and dynamic tables.
- **CRDT sync rooms** provide signed event logs, projections, snapshots, and
  delta sync as a supervised workload. The app shows room workload status and
  events.
- **Media** covers push-to-talk voice, one-way video, and async voice/video
  notes with bounded frame rate and bitrate. Live media is not available on
  constrained E0 links.

See [Content, sync, and media](content-guide.md) and the
use cases for [encrypted chat](use-cases/encrypted-chat.md),
[file transfer](use-cases/file-transfer.md),
[decentralized web](use-cases/decentralized-web.md),
[sandboxed services](use-cases/sandboxed-services.md), and
[voice and video](use-cases/voice-and-video.md).

## Operating a node

- **Roles** determine which keys and features a node offers: desktop, headless
  relay, field relay, and appliance roles each have a defined surface.
- **Supervision** restarts failed workloads with backoff and keeps the
  terminal cause visible; emergency stop tears down tunnels, restores host
  networking, and clears the transmit queue while preserving identity and
  ledgers.
- **Observability** includes qlog, metrics, opt-in OTLP export, diagnostics
  snapshots, review-before-write support bundles, an optional telemetry ingest
  service, and private support-inbox sharing.

See [Node roles](roles.md), [Operator guide](operator-guide.md),
[Observability guide](observability-guide.md), and [Programs](programs.md).

## Guardrails and limits

- Capabilities are bounded by [Limits and restrictions](limits.md) and the
  [threat model](threat-model.md); treat every feature description as
  engineering evidence rather than certification.
- Profile C (garlic routing) has documented anonymity and latency residuals and
  does not claim cover traffic or resistance to a global passive observer.
- Mobile apps and full-duplex real-time conversation at deep-space latency are
  not provided.
- See [Limits and restrictions](limits.md) for numeric caps and fail-closed
  behavior, the [threat model](threat-model.md) for residual risk, and the
  [security policy](../SECURITY.md) for reporting.
