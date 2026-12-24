# Use cases

quantlinks brings encrypted chat, direct file transfer, decentralized web
hosting and browsing, private and group VPNs, sandboxed user-contributed
services, and real-time or asynchronous voice and video onto one post-quantum
identity, capability, and transport substrate. The same system is designed to
run from 10 Gbps fiber down to 5 bps LoRa, HF, or optical links and
store-and-forward paths.

The pages below are goal-oriented walkthroughs. Each states what works today,
what the shared control plane shows, the equivalent `netctl` commands, and the
hard limits recorded in [limits.md](limits.md). For exact per-control behavior
see [Using the app](app-guide.md); for every feature's exposure state see the
[feature catalog](features.md).

![quantlinks control plane overview](assets/screenshots/overview.png "quantlinks control plane overview")

## Scenario guides

- **[Encrypted chat](use-cases/encrypted-chat.md)** — send and receive
  cross-envelope messages, inspect the inbox and store-and-forward state, and
  understand the CRDT room/sync boundary.
- **[Direct file transfer](use-cases/file-transfer.md)** — verified,
  resumable blob transfer on broadband and constrained resource transfers over
  radio paths.
- **[Decentralized web hosting and browsing](use-cases/decentralized-web.md)** —
  publish signed `p2p://` sites, map local aliases, and serve them through the
  HTTP/3 gateway.
- **[Private and group VPNs](use-cases/private-group-vpn.md)** — TUN/QUIC
  overlay paths, `vpn/forward` group authority, split DNS, kill switch, and
  leak testing.
- **[Sandboxed services](use-cases/sandboxed-services.md)** — signed Wasm
  plugins, delegated tokens, deny-by-default WASI sandboxing, and resource
  accounting.
- **[Voice and video](use-cases/voice-and-video.md)** — push-to-talk,
  one-way live video, asynchronous voice/video notes, and envelope cutoffs.
- **[Constrained and delay-tolerant links](use-cases/constrained-and-dtn.md)** —
  E0 parcels, custody, contact plans, sneakernet, and 5 bps–10 Gbps path
  selection.
- **[Mesh network setup with RNode and KISS modems](mesh-network-guide.md)** —
  sign a spectrum policy, configure two or three nodes on a shared LoRa
  channel, verify discovery and paths, and relay messages through a middle
  node.

## One identity, capability, and transport substrate

Every use case runs over the same node identity (`did:key` ML-DSA-87), suite v1
crypto (ML-KEM-1024, ML-DSA-87, AES-256-GCM, SHA-384/512, HKDF-SHA384),
pq-UCAN capability chains, and the E0–E3 envelope model. The transport is
chosen per path instead of per application: small asynchronous messages and
resumable resources travel over E0 parcels, while E1–E3 paths carry direct
streams, QUIC tunnels, and interactive media.

![Pending capability delegations on the Peers and Requests surface](assets/screenshots/peers-requests.png "Peers and Requests delegation inbox")

Capabilities are reviewed as effect previews on **Peers & Requests** or with
`netctl requests`; raw tokens and key material are never rendered. See
[identity-guide.md](identity-guide.md) for custody, delegation, and admin
sessions.

## Shared current boundaries

- quantlinks is alpha software without an independent external security
  review. Treat the guides as engineering walkthroughs, not production
  hardening claims.
- The shared control plane exposes workload/status surfaces for Transfers,
  Sites, Media, and Plugins; it does not provide dedicated chat-room browsing,
  web browsing, VPN session setup, or media-capture screens beyond Messages
  and the controls documented in each guide.
- E0/field operation requires a signed spectrum policy bundle; see
  [policy.md](policy.md) and the offline signer described there.
- Live interactive media, plugins, and TUN/VPN workloads are rejected at E0.
- Contacts, local safety-number verification, and shareable `p2p://contact` links are available in the People card on Peers & Requests (and `netctl workspace`); local blocks affect only this UI/CLI and are not network-level blocks. VPN group/session control remains a hardening area; today's guides use `netctl`, explicit peer IDs, and configuration files where a UI workflow is not yet present.
