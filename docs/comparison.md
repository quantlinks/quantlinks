# How quantlinks compares

quantlinks is a post-quantum peer-to-peer network and service stack in Rust.
You use one identity to chat, share files, host sites, run a private VPN,
offer sandboxed services, and make voice or video calls. Because that
combines an overlay, a VPN, and an application layer, there is no single
1-to-1 clone. The useful comparison is by stack layer: mesh VPNs, privacy
overlays, P2P application runtimes, and post-quantum tunnels.

This page is a product map, not a benchmark. Cells marked **Partial** mean
the capability exists only through extra tools, a framework, a limited
feature, or a different design goal. For what quantlinks itself can do, see
[Capabilities](features.md). For hard limits, see
[Limits and restrictions](limits.md) and the [threat model](threat-model.md).

> [!NOTE]
> Throughput figures in quantlinks docs describe **operating envelopes**, not
> a universal SLA. The E3 fiber envelope covers 100 Mbps–10 Gbps paths.
> [Verification](verification.md) records that 10 Gbps claims need dedicated
> hardware runs; CI-host measurements are not universal SLAs.

## Summary comparison

The table below is the short chart. **Post-quantum native** means the
product ships a quantum-resistant handshake or identity suite as a built-in
default, not as an optional wrapper. **Built-in web / app layer** means the
product itself hosts or runs user-facing services such as chat, file
sharing, sites, or plugins.

| Product | Primary focus | Language | Post-quantum native? | Built-in web / app layer? |
| --- | --- | --- | --- | --- |
| **quantlinks** | PQ P2P overlay, VPN, and app stack | Rust | Yes (CNSA 2.0 suite) | Yes (chat, files, sites, plugins, media) |
| Tailscale / Headscale | Mesh VPN and NAT traversal | Go | No (standard WireGuard) | Partial (Serve/Funnel reverse proxy; no chat) |
| ZeroTier | Layer 2 P2P mesh | C++ / Rust components | No | No |
| Nebula | Scalable overlay networking | Go | No | No |
| Yggdrasil | Encrypted IPv6 mesh overlay | Go | No | Partial (apps can ride the overlay) |
| I2P | Anonymous overlay, eepsites, messaging | Java | No | Yes (eepsites, file sharing, chat) |
| Tor (Onion Services) | Anonymous routing and onion sites | C | No | Yes (onion services) |
| Hyphanet (Freenet) | Censorship-resistant sites and files | Java | No | Yes (sites, files, forums) |
| Holepunch / Pear | P2P runtime for zero-server apps | JavaScript | No | Yes (framework for chat, files, apps) |
| Veilid | Privacy-focused P2P app framework | Rust | No | Yes (framework-level) |
| IPFS / libp2p | Content-addressed P2P and modular networking | Go / Rust / JS | No | Partial (files and gateways; apps extra) |
| Syncthing | Direct encrypted file sync | Go | No | Partial (file sync only) |
| Rosenpass + WireGuard | Post-quantum key exchange for WireGuard | Rust + C | Yes | No |
| Mullvad / Proton VPN | Centralized commercial VPN | Mixed | Partial (PQ WireGuard handshakes) | No |

## Features matrix

Closest peers in each bucket sit beside quantlinks. **Yes** is a built-in
product feature. **Partial** needs extra software, covers only part of the
row, or is a framework rather than a finished app. **No** means the product
does not offer that row.

| Feature | quantlinks | Tailscale / Headscale | ZeroTier | I2P | Veilid | Syncthing | Rosenpass + WireGuard | Holepunch / Pear |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Mesh VPN / TUN | Yes | Yes | Yes | Partial (overlay, not a host VPN) | Partial (framework routing) | No | Partial (tunnels, not a mesh product) | Partial (P2P sockets, not a VPN) |
| Automatic WAN NAT traversal / hole punching | Partial (bounded relay rendezvous and UDP probe for known peers; automated discovery pending) | Yes | Yes | Partial (overlay transports, not direct host tunnels) | Partial (framework routing) | Yes (direct + relays) | Partial (WireGuard path only) | Yes (DHT + hole punching) |
| Self-hostable control plane | Yes (every role is self-hostable) | Partial (Headscale; Tailscale SaaS is default) | Partial (Moons / custom controllers) | Yes | Yes | Yes | Yes | Yes |
| Post-quantum native (CNSA 2.0 / ML-KEM / ML-DSA) | Yes | No | No | No | No | No | Yes (PQ handshake; WireGuard data plane) | No |
| Encrypted chat | Yes | No | No | Yes | Partial (build on the framework) | No | No | Partial (build on the runtime) |
| Direct file transfer / sync | Yes | Partial (Taildrop) | No | Yes | Partial (framework) | Yes | No | Partial (framework) |
| Decentralized web hosting | Yes (`p2p://` sites) | Partial (Serve/Funnel on a tailnet) | No | Yes (eepsites) | Partial (framework) | No | No | Partial (framework) |
| User-contributed APIs / plugins | Yes (sandboxed plugins) | No | No | Partial (I2P apps) | Yes (framework) | No | No | Yes (framework) |
| Voice / video | Yes (bounded desktop media) | No | No | Partial (third-party apps) | Partial (framework) | No | No | Partial (framework) |
| Constrained / radio / DTN links | Yes (E0 parcel, LoRa, store-and-forward) | No | No | No | No | No | No | No |
| Anonymity overlay | Partial (Profile C; documented residuals) | No | No | Yes | Partial (privacy routing) | No | No | No |
| High-throughput design target | Yes (E3 fiber envelope; hardware-dependent) | Yes (WireGuard) | Yes | No (latency over bandwidth) | Partial (framework-dependent) | Yes (LAN/WAN sync) | Yes (WireGuard) | Partial |
| Desktop apps (Linux / macOS / Windows) | Yes | Yes | Yes | Partial (Java router + console) | Partial (node / SDK, not a consumer suite) | Yes | Partial (CLI tooling) | Partial (Pear runtime / apps) |

quantlinks does **not** claim Tor- or I2P-grade anonymity. Profile C garlic
routing has documented residuals and does not provide cover traffic or
resistance to a global passive observer. See the
[threat model](threat-model.md).

For automatic WAN traversal, quantlinks currently provides VPN/TUN, local
network mesh discovery, and bounded relay rendezvous with a single-socket UDP
probe for peers whose candidates are already coordinated. Automated private
discovery, same-socket hole punching, and live relay allocation target E2/E3
and are specified in
[ADR 0036](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0036-secure-dht-discovery-and-nat-traversal.md); E0/E1
keep their parcel, mesh, and relay paths.

## Direct P2P overlay and encrypted mesh VPNs

These are the closest architectural competitors for encrypted node-to-node
networks on macOS, Linux, and Windows.

- **Tailscale / Headscale.** Built on WireGuard, Tailscale is the
  user-friendly overlay benchmark: install, sign in, and devices appear.
  Headscale is the self-hosted control plane. It is not a P2P web-hosting
  stack and is not post-quantum in the CNSA 2.0 sense. Chat, sites, and
  plugins sit outside the product.
- **ZeroTier.** A mature Layer 2 mesh with encrypted tunnels, self-hosted
  Moons, and custom controllers. It joins networks; it does not provide
  chat, file sharing, or a quantum-resistant suite.
- **Nebula.** Slack’s overlay focuses on discovery and high-performance
  tunnels across networks. It has no built-in app layer.
- **Yggdrasil.** An experimental end-to-end encrypted IPv6 mesh with
  decentralized routing. It shares the P2P overlay ethos; throughput and
  the app ecosystem differ from a desktop chat/file/VPN product.

Choose these when the job is “join machines on a private network.” Choose
quantlinks when the same identity should also chat, move files, host
`p2p://` sites, and keep a CNSA 2.0 suite on the wire.

## Decentralized web overlays and privacy networks

These products prioritize anonymous routing and overlay services over raw
bandwidth.

- **I2P.** An anonymous overlay with eepsites, P2P file sharing, and
  messaging. Latency and throughput are the usual tradeoff versus a
  fiber-oriented transport.
- **Tor Onion Services.** The standard for anonymous overlay hosting.
  Strong anonymity, poor fit for high-speed file transfer or heavy APIs.
- **Hyphanet (formerly Freenet).** Censorship-resistant communication,
  file sharing, and decentralized sites/forums.

quantlinks includes an optional garlic/onion profile for private browse
and censored-network access, and it also runs a direct/multipath profile
for file transfer and trusted VPNs. Routing is selected per session by
policy. Anonymity limits stay those in the [threat model](threat-model.md).

## P2P data, hosting, and application stacks

These compete on decentralized apps, file sharing, and peer-to-peer APIs.

- **Holepunch / Pear.** A peer-to-peer runtime for zero-server apps,
  including chat, files, and web-like programs.
- **Veilid.** A Rust, privacy-focused P2P application framework for chat
  and direct-share services without central servers. One of the closest
  modern Rust peers at the framework layer.
- **IPFS / libp2p.** The modular P2P stack for content-addressed files and
  decentralized hosting, with rust-libp2p available to builders.
- **Syncthing.** Direct, encrypted, high-speed folder sync without a
  central cloud. It does not provide VPN, chat, or sites.

Holepunch, Veilid, and libp2p are building blocks. quantlinks ships a
desktop app, daemon, and local control plane so a user can pair, message,
transfer, and host without assembling a separate stack.

## Post-quantum VPN and tunneling

If the differentiator is ML-KEM / ML-DSA and CNSA 2.0 alignment inside a
tunnel:

- **Rosenpass.** An open-source post-quantum key-exchange wrapper for
  WireGuard, written in Rust. It upgrades tunnels; it does not add web
  hosting, chat, or file transfer.
- **Mullvad / Proton VPN.** Commercial VPNs have rolled out post-quantum
  WireGuard key exchanges. They remain centralized VPN services, not
  decentralized P2P overlays.

quantlinks uses a strict CNSA 2.0 suite by default: ML-KEM-1024, ML-DSA-87,
AES-256-GCM, SHA-384/SHA-512, and no classical-only fallback on the wire.
That suite covers identity and transport, not only the VPN handshake.

## Where quantlinks is different

The combination that is hard to assemble from the products above:

- Rust transport designed across envelopes, from constrained radio up to
  the E3 fiber envelope (100 Mbps–10 Gbps). Treat measured 10 Gbps as a
  hardware-run result, not a default claim.
- CNSA 2.0 post-quantum cryptography on by default, with no classical-only
  wire fallback.
- One application layer: encrypted chat, direct file transfer, `p2p://`
  web hosting, private and group VPNs, sandboxed user-contributed
  services, and bounded voice/video.

Stitching WireGuard, Rosenpass, a reverse proxy, and separate chat or file
tools can cover pieces of that list. It does not give one identity,
capability model, and overlay for all of them.

## When to choose what

| I want to… | Start with |
| --- | --- |
| Join laptops and servers on a simple mesh VPN | Tailscale / Headscale, ZeroTier, or Nebula |
| Sync folders between my own machines | Syncthing |
| Publish or browse with strong anonymity | Tor Onion Services, I2P, or Hyphanet |
| Build a custom P2P app from a runtime | Holepunch / Pear, Veilid, or IPFS / libp2p |
| Add post-quantum key exchange to WireGuard only | Rosenpass + WireGuard |
| Use a commercial privacy VPN | Mullvad or Proton VPN |
| Chat, share files, host sites, and run a PQ overlay/VPN from one desktop identity | quantlinks — [Quick start](quickstart.md) |

## Learn more

- [Capabilities](features.md) — what you can do in the app, requirements, and limits
- [Using the app](app-guide.md) — guided setup, pairing, messages, files, and VPN
- [Networking, routing, and VPNs](networking-guide.md) — envelopes, profiles, and tunnels
- [Limits and restrictions](limits.md) — numeric caps and non-goals
- [Threat model](threat-model.md) — residual risks and non-claims
- [Verification](verification.md) — how throughput and conformance are measured
