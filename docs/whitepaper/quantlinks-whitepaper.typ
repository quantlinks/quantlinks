// quantlinks architecture whitepaper
// Built from the architecture specification. See docs/README.md.
#set document(
  title: "Cross-Platform Post-Quantum P2P Network and Service Architecture in Rust",
  author: "quantlinks",
  date: datetime(year: 2026, month: 12, day: 16),
  keywords: ("post-quantum", "P2P", "Rust", "CNSA 2.0", "QUIC", "networking"),
)

#let accent = rgb("#1f5f9e")
#let accent-dark = rgb("#163f6b")
#let ink = rgb("#172033")
#let muted = rgb("#5b677a")
#let rule = rgb("#d7deea")
#let header-fill = rgb("#e8eef8")
#let stripe = rgb("#f6f8fc")
#let callout-fill = rgb("#f2f6fc")

#set text(font: ("Libertinus Serif", "New Computer Modern"), size: 10pt, fill: ink, lang: "en")
#set par(justify: true, leading: 0.72em, spacing: 0.85em)
#set heading(numbering: "1.1")

#show link: set text(fill: accent)
#show raw: set text(size: 0.9em)
#show heading.where(level: 1): it => block(above: 1.4em, below: 0.9em, width: 100%, stroke: (bottom: 1.1pt + accent), inset: (bottom: 5pt))[
  #text(size: 17pt, weight: "bold", fill: accent-dark, it)
]
#show heading.where(level: 2): it => block(above: 1.1em, below: 0.55em, width: 100%)[
  #text(size: 12pt, weight: "bold", fill: accent-dark, it)
]
#show heading.where(level: 3): it => block(above: 0.9em, below: 0.45em, width: 100%)[
  #text(size: 10.5pt, weight: "bold", fill: accent-dark, it)
]

#set page(
  paper: "a4",
  margin: (top: 2.1cm, bottom: 1.9cm, x: 1.6cm),
  header: context {
    set text(size: 7.3pt, fill: muted)
    grid(columns: (1fr, auto), align: (left, right),
      [quantlinks · Architecture Whitepaper],
      [Post-Quantum P2P Network and Service Architecture],
    )
    v(-5pt)
    line(length: 100%, stroke: 0.5pt + rule)
  },
  footer: context {
    set text(size: 7.3pt, fill: muted)
    grid(columns: (1fr, auto, 1fr), align: (left, center, right),
      [CC BY 4.0 · quantlinks],
      [Page #counter(page).display()],
      [quantlinks/quantlinks],
    )
  },
)

// ---------- Cover ----------
#page(header: none, footer: none, numbering: none, margin: (x: 2.2cm, top: 2.4cm, bottom: 2.2cm))[
  #set par(justify: false)
  #v(0.4cm)
  #align(center)[#image("../../images/logo.jpg", width: 65%)]
  #v(0.6cm)
  #text(size: 9pt, fill: accent, weight: "bold", tracking: 1.4pt)[QUANTLINKS · ARCHITECTURE WHITEPAPER]
  #v(0.15cm)
  #text(size: 23pt, weight: "bold", fill: accent-dark)[Cross-Platform Post-Quantum P2P Network and Service Architecture in Rust]
  #v(0.3cm)
  #line(length: 30%, stroke: 1.1pt + accent)
  #v(0.3cm)
  #text(size: 10.5pt, fill: muted)[
    A unified architecture for encrypted chat, direct file transfer, decentralized web hosting,
    private and group VPNs, sandboxed user-contributed services, and real-time and asynchronous
    voice and video — from 10\,Gbps fiber to 5\,bps constrained links.
  ]
  #v(1fr)
  #block(width: 100%, fill: stripe, stroke: (left: 2pt + accent), inset: 12pt, radius: 2pt)[
    #set text(size: 8.8pt)
    #grid(columns: (auto, 1fr), column-gutter: 14pt, row-gutter: 4pt,
      [*Document*], [Architecture whitepaper],
      [*Version*], [1.0 (16 December 2026)],
      [*Publisher*], [quantlinks · https://github.com/quantlinks],
      [*Licence*], [CC BY 4.0],
    )
  ]
]

// ---------- Table of contents ----------
#page(numbering: none)[
  #show heading: it => it
  #text(size: 19pt, weight: "bold", fill: accent-dark)[Contents]
  #v(0.2cm)
  #line(length: 100%, stroke: 0.8pt + rule)
  #v(0.3cm)
  #show outline.entry.where(level: 1): set text(size: 10pt, weight: "bold")
  #outline(title: none, depth: 2, indent: 1.2em)
]
// Restart page numbering for the body.
#set page(numbering: "1")
#counter(page).update(1)

// ---------- Body ----------
The proposed system is architected as a modular Cargo workspace in Rust for Linux, macOS, and Windows that unifies seven workloads—encrypted chat, direct file transfer, decentralized web hosting and browsing, private VPNs, group VPNs, sandboxed user-contributed services, and real-time and asynchronous voice/video—over a shared post-quantum identity, capability, and transport substrate. Rather than routing every workload through a single overlay topology, the design separates a deterministic #strong[sans-io protocol core], an #strong[adaptive QUIC and TUN I/O engine] built on published noq 1.7.0 and tun-rs3, and #strong[four selectable routing profiles]: zero-hop QUIC Multipath for multi-gigabit direct transfers, self-certifying compact spanning-tree mesh routing for ad-hoc overlays, unidirectional multi-hop garlic tunnels for metadata-sensitive sessions, and a store-and-forward parcel plane for links from 5 bps to 10 kbps4. Post-quantum security uses strict CNSA 2.0 primitives (ML-KEM-1024, ML-DSA-87, AES-256, SHA-384/SHA-512, and stateful LMS/XMSS release signing), with ML-KEM-1024 or the SecP384r1MLKEM1024 hybrid where the TLS stack requires a hybrid group, via rustls and aws-lc-rs; suites are versioned so a successor can run side-by-side during migration, while authorization uses attenuated pq-ucan capability chains across both peer requests and Wasmtime Component Model plugins8. Four cross-platform constraints, one operational constraint, and one dynamic-range constraint govern the architecture. First, #strong[10 Gbps UDP and TUN acceleration is asymmetric across operating systems]: Linux provides mature UDP Generic Segmentation Offload (GSO), Generic Receive Offload (GRO), io\_uring, and multi-queue TUN offloading2, whereas Firefox engineering findings on quinn-udp (updated September 2025) report Windows User-mode Receive Offload (URO) and Send Offload (USO) disabled due to missing segment lengths on ARM64/WSL and driver packet-loss or crash regressions, and macOS offers no UDP GSO/GRO equivalent2. Second, #strong[single-flow QUIC cannot saturate 10 Gbps on general-purpose Rust stacks] without multi-connection sharding, enlarged kernel and stream buffers, and offloading signature verification off the I/O reactor16. Third, #strong[10 Gbps throughput and strong anonymity are mutually exclusive]: according to the I2P project's own figures (not independent measurements), multi-hop garlic routing incurs 1–3 second round-trip times versus roughly 200–500 ms for Tor circuits5, requiring explicit per-session profile selection rather than global onion routing. Fourth, #strong[pure-Rust post-quantum crates lack third-party audits and FIPS validation]: RustCrypto's ml-kem (v0.3.3) and ml-dsa explicitly warn that they have never been independently audited20, libcrux remains pre-release (\<0.1) without stack/heap zeroization guarantees22, and no pure-Rust cryptographic library had achieved FIPS 140-3 validation as of an August 2025 industry review (whereas AWS-LC modules have received FIPS 140-3 validations for ML-KEM and submitted ML-DSA modules)10.



A fifth constraint is operational rather than cryptographic: #strong[the system requires an explicit management plane, not a CLI facade over daemon flags]. Identity keys, TUN devices, sockets, and routing policy must be owned by exactly one privileged process, and every human interface—the desktop application, the CLI, and remote administration—must be an unprivileged client that authenticates over a versioned local API. Configuration, key custody, workload lifecycle, documentation, and the update path are specified in the control plane section below rather than left to convention.



A sixth constraint is dynamic range: #strong[the same system must sustain 10 Gbps on fiber and remain correct and useful at 5 bps on LoRa, HF, or optical links]—a span of more than nine orders of magnitude in throughput. This is not a matter of adding a slow driver. At 5 bps, per-message overhead dominates, an ML-DSA-87 signature is measured in hours of airtime, round-trip times can exceed a minute, and the control plane cannot afford O(n) announce flooding. The transport, discovery, authorization, and application layers must therefore be envelope-parametric: they share one identity, one capability model, and one content model, while the wire protocol, discovery mechanism, and pacing policy change per envelope. The constrained plane must not impose its limits on the fast path, and the fast path must not assume the constrained plane away.



= System Layering and GitHub Workspace Organization

The repository is organized as a multi-crate Cargo workspace that isolates pure protocol state machines (sans-io) from OS-specific socket/TUN drivers and user-facing subsystems. Following the architectural split in noq/noq-proto and s2n-quic1, keeping packet parsing, state transitions, and authorization checks synchronous and platform-agnostic inside core protocol crates enables deterministic property testing, fuzzing, and formal verification without OS socket dependencies27.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 8.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (24.6fr, 26.1fr, 30.2fr, 19.0fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Workspace Crate], [Architectural Responsibility], [Primary Upstream Crates / Specs], [Execution Plane]),
    [net-crypto], [CNSA 2.0 suite registry, identity, AEAD framing, key lifecycle, bounded signing pool], [rustls (0.23.48+), aws-lc-rs, libcrux-\*, ml-dsa, hbs-lms, xmss], [Control + CPU Pool],
    [net-auth], [pq-ucan delegation, lease and revocation-epoch semantics, did:key principal verification], [pq-ucan, UCAN 1.0 (ucan/dlg\@1.0.0)], [Control Plane],
    [net-transport-proto], [Sans-io QUIC Multipath, QAD, QNT hole-punching, BBR/CUBIC, ECN state (E1+)], [published noq-proto 1.7.0], [Data Plane],
    [net-transport-io], [OS-adaptive UDP batching/offload, completion I/O, socket buffer tuning (E1+)], [published noq 1.7.0, tokio, compio (optional bulk/disk)], [Data Plane],
    [net-fastpath], [Mutually authenticated QUIC fast paths, relay rendezvous, and direct/relay path selection], [net-crypto, net-transport-io, net-transport-proto, net-vpn, tokio], [Data Plane],
    [net-envelope], [Per-path envelope and suite selection, wire-cost accounting, limit enforcement, downgrade pinning], [internal policy model], [Control + Data Plane],
    [net-mesh], [Identity-addressed mesh packets, bounded path tables, and sans-io forwarding decisions], [net-crypto], [Data Plane],
    [net-constrained], [Sans-io parcel, DODAG, custody, and store-and-forward core for E0–E1], [RFC 6550/6206/9171-informed, noq-independent], [Data Plane],
    [net-air], [Airtime ledger, duty-cycle and regional regulatory profiles, CSMA/LBT, fragmentation], [ETSI EN 300 220, FCC Part 15.247], [Data Plane],
    [net-air-iface], [RNode, KISS, AX.25, serial, BLE, and Pipe interface drivers], [RNode firmware protocol, serial2 (optional hardware feature)], [Data Plane],
    [net-parcel], [Custody queues, TTL, priority, sequence-vector sync, sneakernet bundles], [redb, SHA-384], [Control + Storage],
    [net-resource], [Sans-io constrained resource offers, chunk framing, retransmission, and resumable reassembly], [net-crypto, net-mesh, SHA-384], [Data Plane],
    [net-dtn], [Contact plans, schedule-aware routing, custody signals, deep-space leases], [BPv7/LTP-informed, noq-independent], [Control + Relay],
    [net-resilience], [Link adaptation, FEC/HARQ, NACK-only ARQ, path diversity, make-before-break], [E0 fountain codec, LDPC, airtime model], [Data Plane],
    [net-media], [PTT state machine, portable reference codecs, jitter buffer, media bundles, transcripts], [portable reference codecs, E0 fountain codec], [Data Plane],
    [net-policy], [Deployment policy bundles, spectrum and residency constraints, locale defaults, provenance], [serde, schemars, ICU4X], [Control Plane],
    [net-overlay], [Kademlia DHT records, compact spanning-tree mesh, garlic/onion multiplexing], [HyperDHT-model RPC, Ironwood-model CRDT-Set tree], [Control + Relay],
    [net-vpn], [Cross-platform L3 TUN, RFC 9221 datagram tunneling, isolated subnet policy], [tun-rs, Wintun (wintun-embed), utun], [Sync / Multi-Queue Data Plane],
    [net-blobs], [Content-addressed SHA-384 Merkle verified streaming and .bitfield resume], [sha2, merkle-tree, redb, reflink-copy], [Data Plane],
    [net-sync], [CRDT rooms/documents, signed append-only logs, local relational state projection], [loro / automerge (v3)], [Control + Storage],
    [net-web], [Local HTTP/3 gateway, signed site manifests, compressed signed bundles], [hyper, hyper-rustls], [Control + Local Gateway],
    [net-plugins], [Sandboxed Wasmtime Component Model host and local UDS/Named-Pipe gRPC IPC], [wasmtime (WASI 0.3), interprocess, tonic / grpc], [Sandbox / IPC Boundary],
    [net-support], [Private support-inbox invitations, one-bundle grants, and scoped reader authorization], [net-crypto, serde], [Control Plane],
    [net-telemetry], [Typed consent-based telemetry fields and privacy-preserving public projections], [net-crypto, serde], [Control Plane],
    [net-telemetry-collector], [Authenticated telemetry ingestion and k-anonymous public dataset aggregation], [net-crypto, net-telemetry, serde, serde_json], [Control Plane],
    [node-daemon], [Unified CLI, background service lifecycle, policy engine, qlog telemetry], [hand-rolled CLI parser, tracing, qlog], [Orchestrator],
    [net-config], [Declarative configuration schema, policy bundles, layered resolution, provenance, migration, plan/diff], [serde, schemars, figment-style layering], [Control Plane],
    [net-api], [Versioned management IDL, JSON transcoding, streaming events, session authority], [tonic, prost, connect-style transcoding], [Control Plane],
    [net-supervisor], [Workload state machines, health checks, restart policy, resource governors], [tokio-util, backoff], [Control Plane],
    [net-keystore], [OS keychain binding, encrypted-file fallback, unlock policy, rotation, recovery shares], [keyring, argon2, zeroize, secrecy], [Control Plane],
    [net-resolver], [Split-DNS, per-peer names, DoQ upstream], [hickory-resolver], [Control + Data Plane],
    [net-update], [Signed manifest verification, anti-rollback counter, health-gated rollback], [ML-DSA-87 / LMS / XMSS verification, monotonic counter store], [Control Plane],
    [net-obs], [Metrics, redacted log pipeline, qlog sampling, suite/contact-window telemetry, support bundles], [metrics, opentelemetry-otlp, tracing], [Control Plane],
    [netctl], [Thin management client; enforces CLI/GUI parity], [net-api client], [Control Plane (unprivileged)],
    [net-ui], [Desktop control plane shell; frontend shared with headless web mode], [Tauri v2, shared TypeScript bundle], [Control Plane (unprivileged)],
    [net-local-ipc], [User-scoped local IPC endpoints, listeners, and peer-credential checks], [interprocess, nix], [Control Plane],
    [net-release], [Reproducible release tooling, SBOM, signed manifests, and docs-site generation], [CycloneDX, SLSA helper inputs], [Control Plane],
    [net-verification], [Cross-role conformance vectors, commons acceptance, and verification fixtures], [quantlinks-conformance-v1/v2], [Verification],
  )
]



= Cryptographic Foundation and CNSA 2.0 Compliance Posture

The system replaces classical-only P2P identities—such as legacy classical P2P identifiers6—with a post-quantum identity layer built to the NSA CNSA 2.0 timeline. CNSA 2.0 mandates compliance in new national security system acquisitions starting January 1, 2027, phase-out of non-compliant gear by December 31, 2030, and full use by December 31, 2031, while NIST IR 8547 (published October 27, 2026) deprecates quantum-vulnerable public-key algorithms after 2030 and disallows them after 2035 regardless of key size8.



== Algorithm Selection and Suite Lifecycle

Cryptography is organized as a #strong[suite registry], not a set of per-node profiles. A suite is an atomic, versioned bundle of primitives—KEM, signature, AEAD, hash, Merkle construction, KDF, and RNG—and a session uses exactly one suite. #strong[Suite v1 is strict CNSA 2.0]: ML-KEM-1024 for key establishment, ML-DSA-87 for signatures, AES-256-GCM for bulk encryption, SHA-384/SHA-512 for hashing and Merkle trees, and LMS/XMSS for release signing8. There is no classical-only fallback: X25519, Ed25519, ChaCha20-Poly1305, BLAKE3, ML-KEM-768, ML-DSA-65, and SLH-DSA are not part of the wire protocol. Where TLS requires a hybrid group, the CNSA-approved SecP384r1MLKEM1024 is used and bound into the same suite.



A node may carry several suites at once, but a session is pinned to one. Peers advertise supported suite identifiers; policy supplies #raw("allowed_suites"), a #raw("suite_floor"), and a preference order; the highest common suite above the floor is selected and bound into the transcript. There is no algorithm-level negotiation and no downgrade below the floor. A suite moves through #raw("active"), #raw("deprecated"), #raw("disabled"), and #raw("removed"); deprecated suites remain accepted for a 24-month overlap window, new sessions prefer the successor, and maintainers declare the sunset. An emergency #raw("disabled") state exists for a cryptanalytic break, and #raw("netctl crypto status") reports the current state.



Crypto objects are length-prefixed and suite-tagged, so a future suite can change key, signature, ciphertext, and tag sizes without changing the framing. A stable identity root signs per-suite verification keys; the DID document lists multiple verification methods during migration, and the short handle derives from the root, so it survives a suite change. Adding a successor suite is a registry and provider change, not a protocol rewrite; it can run side-by-side with suite v1 until v1 is removed from the code.



The E0 constrained plane uses the same suite. Asymmetric operations are confined to an off-air trust ceremony performed over USB, local WiFi, QR-carried bundles, or sneakernet; the air carries only AES-256-GCM ratchets with a two-byte counter and a 128-bit tag. Key establishment at the ceremony uses ML-KEM-1024 with a strong pre-shared key, and the identity document is ML-DSA-87. Post-quantum forward secrecy is bounded by the rekey interval, which is daily or opportunistic over a better link; that bound is stated in the UI rather than implied.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 8.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (18.0fr, 24.4fr, 38.4fr, 19.2fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Cryptographic Role], [Suite v1 (Strict CNSA 2.0)], [Wire Sizes (Key / Signature or Ciphertext)], [Primary Rust Backing]),
    [Transport Key Exchange], [ML-KEM-1024, or SecP384r1MLKEM1024 where TLS requires a hybrid group8], [ML-KEM-1024: 1,568 B pk, 1,568 B ct], [rustls + aws-lc-rs11],
    [Bulk Symmetric Cipher], [AES-256-GCM (256-bit keys)8], [16 B tag + 12 B nonce], [aws-lc-rs / libcrux-aes22],
    [E0 Link Bootstrap (off-air ceremony)], [ML-KEM-1024 + PSK, ML-DSA-87], [ML-KEM-1024: 1,568 B pk / 1,568 B ct; ML-DSA-87: 2,592 B pk / 4,627 B sig; 0 B on air], [aws-lc-rs / libcrux],
    [E0 Per-Parcel Protection], [AES-256-GCM ratchet, 128-bit tag], [16 B tag + 2 B counter], [aws-lc-rs],
    [Peer & Site Identities], [ML-DSA-87 (FIPS 204 Parameter Set III)8], [ML-DSA-87: 2,592 B pk, 4,627 B sig9], [aws-lc-rs (1.18.0+) / ml-dsa18],
    [Root Anchors & Releases], [LMS or XMSS (NIST SP 800-208)8], [LMS M4\_H20\_W8: 48 B pk, 1,112 B sig39], [hbs-lms, xmss],
    [Content Integrity / Merkle], [SHA-384 / SHA-512 Merkle tree8], [48 B – 64 B digest], [sha2, aws-lc-rs],
  )
]



== Rust Crate Selection and Build Trade-offs

Per the Rust Foundation's December 2026 post-quantum report, ring has no post-quantum algorithms and was deprecated as a crypto provider in rustls 0.23.4818. Because quinn and quinn-proto still pull in ring by default43, every workspace crate must disable default TLS features and bind rustls (0.23.48+) to aws-lc-rs (1.18.0+ for both ML-KEM and ML-DSA)11. Two toolchain trade-offs shape this choice: s2n-tls does not build under Windows MSVC (supporting Unix and Windows GNU/MinGW only)26, and aws-lc-rs compiles C/assembly code (introducing C-toolchain requirements on Windows and build-system complexity)44. Even so, rustls backed by aws-lc-rs is currently the most mature unified TLS 1.3 stack supporting Linux, macOS, and Windows MSVC out of the box with FIPS 140-3–backed AWS-LC primitives23. For application-level signatures and no\_std or pure-Rust contexts, net-crypto abstracts two secondary providers behind a trait boundary. Cryspen's libcrux (libcrux-ml-kem, libcrux-ml-dsa, and rustls-provider-libcrux-pq) offers HACL\*/hax formally verified implementations with runtime AVX2 and AArch64 NEON SIMD dispatch and unpacked key APIs, though its crates remain \<0.1 pre-release as of late 2026 without guaranteed stack/heap zeroization22. RustCrypto's ml-kem (v0.3.3), ml-dsa, hbs-lms, and xmss provide pure-Rust zeroize-enabled implementations targeting final FIPS 203/204 and SP 800-208 specifications20; because older Round 3 Kyber/Dilithium crates are not wire-compatible with final FIPS standards and RustCrypto crates carry explicit "never independently audited" warnings, CI must validate every provider against official NIST ACVTS Known Answer Test (KAT) vectors18. Both providers implement the same suite: the registry selects the suite, and the provider trait selects an implementation.



== Hot-Path Amortization for Post-Quantum Overhead

An ML-DSA-87 verification key (2,592 bytes) and signature (4,627 bytes) consume 7,219 bytes combined9—over 75 times a classical 96-byte signature footprint39. Attaching raw ML-DSA-87 signatures to individual chat frames or VPN packets would cripple low-bandwidth links. Asymmetric signatures are therefore confined to did:key identity documents, UCAN delegation chains, website manifests, and batched CRDT commit roots, where a 4,627-byte signature over a 10 MB payload adds just 0.04% overhead9. Furthermore, benchmark measurements of ML-DSA-87 signing report high timing variance (coefficient of variation 65.64%, with p99 latency roughly 3.17 times the mean)46. Pre-allocating framing buffers and dispatching all asymmetric signing and verification operations to a bounded CPU worker pool ensures async network reactors remain responsive under bursty P2P traffic18.



At E0 the rule is stronger: #strong[no asymmetric operation appears on the air at all]. A single ML-DSA-87 signature is 4,627 bytes, which is two hours of airtime at 5 bps before any payload, and an ML-KEM-1024 ciphertext is 42 minutes. Signatures and KEMs are therefore confined to trust ceremonies and to E1+ links; E0 parcels carry symmetric tags derived from a ratchet. This is not a compromise of the post-quantum posture but its consequence: the identity layer remains post-quantum, while the constrained wire carries no long-lived public-key material.



== Identity Custody, Rotation, and Recovery

The identity layer is post-quantum, but the preceding sections specify only its public half. Private key custody is a control-plane responsibility with a hard environmental constraint: current Secure Enclave and TPM 2.0 generations expose no ML-DSA-87 signing primitive, so identity keys are software keys whose protection at rest is an OS-keystore-wrapped data-encryption key—Keychain on macOS, DPAPI/Credential Manager on Windows, and Secret Service on Linux—with an Argon2id-derived key as the fallback on systems without a usable store104. The design states this plainly rather than implying a hardware binding it cannot deliver.



Two key classes are distinguished. A #strong[node key] is stable, unattended, and used for relay duties, transport authentication, and DHT announcements, so it must be unlockable at boot without a human present. A #strong[user identity key] carries social authority—site ownership, group membership, delegation issuance—and requires explicit unlock with idle re-lock and a bounded session. Conflating the two forces an operator to choose between an unattended node and a protected identity, and every deployed system that conflates them eventually chooses convenience.



Because the long-form identity is too large for constrained links, identity is two-tier everywhere. A #strong[long identity] is the #raw("did:key") principal with its ML-DSA-87 key; a #strong[short handle] is an 8-byte SHA-384 prefix of that key, bound to the long form by a signed record. The air carries the handle, never the long form; the binding is exchanged during a trust ceremony or over an E1+ link and cached. Rotation re-issues the handle under the signed successor record, so a peer that has only ever seen the handle can follow the chain when it next reaches a better link. A node that never reaches a better link rotates at a ceremony rather than spontaneously, because proving a new key on the air would require exactly the asymmetric operation E0 forbids.



Because #raw("did:key") is self-certifying and immutable, an identity cannot be rotated in place: the identifier is a hash of the key it would have to replace103. Rotation therefore needs a layer above it—a signed successor record published in the DHT (E2+) or distributed at a ceremony or over E1+ when the identity is constrained, carrying a monotonic version, the replacement key, and an overlap window during which both verify. Verifiers follow the chain to the current key and reject branching or rollback. A compromise publishes a terminal chain entry with no successor, which converges with the UCAN revocation gossip described above. Without this, key compromise is unrecoverable and multi-device identity—one human, several nodes—has no anchor; with it, each device holds a delegated key, and rotation stays local.



Recovery uses Shamir shares of the identity seed or delegation to a named recovery principal under UCAN, and the loss semantics are documented explicitly because they cannot be softened later. Keys are zeroized on drop, memory-locked, excluded from core dumps and crash reporting (#raw("PR_SET_DUMPABLE") on Linux, WER exclusion on Windows), and never serialized into configuration, logs, or support bundles; plugins receive opaque handles and scoped tokens rather than key material or an ambient environment.



= Transport Layer and Bandwidth Scaling from 10 Gbps to 5 bps

== Unified QUIC Multipath and NAT Traversal via noq

On E1 and above, all peer-to-peer control, file, chat, and web streams run over #strong[noq / noq-proto] (published crates 1.7.0; ADR 0003 depends on upstream without vendoring a fork), while Layer 3 VPN traffic travels inside #strong[RFC 9221 Unreliable QUIC Datagrams] over the same authenticated session1. Unlike wrapping multiple paths beneath standard quinn, noq implements three draft QUIC extensions natively inside the protocol state machine1. #strong[QUIC Multipath] treats direct IPv4, direct IPv6, LAN multicast, and relay links as first-class QUIC paths with independent per-path congestion control and loss detection, eliminating ad-hoc congestion-controller reset hacks4. #strong[QUIC Address Discovery (QAD)] learns reflexive public addresses over encrypted QUIC packets rather than plaintext STUN, avoiding protocol ossification and preserving user privacy4. #strong[QUIC NAT Traversal (QNT)] executes UDP hole punching as a congestion-aware QUIC operation, falling back seamlessly to Holepunch-model relays only when symmetric NATs block direct punches4. Using unreliable QUIC datagrams for VPN packets prevents TCP-over-TCP congestion collapse while retaining QUIC's TLS 1.3 security, connection migration, and NAT traversal1. E0 does not use QUIC or IP; it runs the parcel plane described in the operating-envelopes section, because a single 1,200-byte QUIC Initial is 32 minutes of airtime at 5 bps.



== Session Establishment and the Post-Quantum Handshake Budget

#raw("did:key") is not an X.509 identity, so the architecture must specify how it binds to a QUIC connection. Three options are viable and the choice is per-profile: raw public keys per RFC 7250, where the certificate field carries the ML-DSA-87 key and the handshake signature proves possession94; a self-signed X.509 wrapper for the rare enterprise path that cannot accept RPK; or a short ephemeral TLS handshake followed by application-level #raw("did:key") authentication on a control stream, which keeps the post-quantum signature out of the handshake entirely. Peer sessions default to RPK because it carries one key and one signature rather than a chain.



ALPN separates the six application planes—control, chat, blobs, web, media, and VPN datagrams—so policy can deny a plane before any application data flows. The UCAN invocation is carried once per connection on the control stream, bound to the TLS exporter, and re-evaluated on session resumption and on Multipath migration; a capability verified on path A must not silently persist onto a path B with a different peer address.



Post-quantum signatures collide with QUIC's anti-amplification rules, and this is the most concrete under-specified defect in the current design. An ML-DSA-87 public key and signature together occupy 7,219 bytes, so a two-certificate chain is roughly 14 KB—far beyond the 1,200-byte Initial packet, and beyond the three-times-received budget a server may spend before it has validated the client address under RFC 9000 §8.1105. The consequence is not fragmentation but round trips: the client must send roughly five kilobytes before the server can legally deliver its certificate flight, and every new connection pays that cost. Four mitigations are specified: raw public keys to remove the chain, TLS certificate compression (RFC 8879 and the compression draft) to shrink what remains95, session resumption to skip certificates entirely on reconnect, and the application-level authentication mode above. Constrained-link profiles additionally cap the offered chain and prefer resumption, since a fourteen-kilobyte handshake is a material fraction of a 10 kbps–100 Mbps budget.



None of these mitigations reach E0. At 5 bps a 1,200-byte QUIC Initial is 32 minutes, an ML-DSA-87 certificate flight is over six hours of airtime—more than three weeks of wall-clock time at a 1% duty cycle—and even a resumed PSK handshake is several minutes. E0 therefore has no handshake at all: peers establish a session during an out-of-band trust ceremony, carry ML-KEM-1024 and ML-DSA-87 only in that ceremony, and use a symmetric ratchet on the air. Resumption is not an optimization at E0; it is the only mode, and the ceremony is the unit of key management.



0-RTT is permitted only for idempotent blob range requests, where replay is harmless by construction. It is forbidden for UCAN invocations, CRDT operations, chat sends, resolver updates, and any control-plane mutation; the daemon keeps a replay cache keyed by nonce for the one place early data is accepted. Profile C disables 0-RTT outright, because an early-data fingerprint is itself a linkability signal. At E0 the connectionless parcel is the default and there is no handshake to be early to; replay is bounded by message-identifier dedupe, expiry, and a per-source sequence window, and capability-bearing parcels remain excluded from any path that lacks a verified session.



Wire version and minimum version are negotiated explicitly in the control stream in addition to ALPN, and a peer that cannot meet the profile's floor is rejected rather than downgraded; negotiated parameters are bound into the transcript so an intermediary cannot strip them. Finally, UCAN validity is expressed in wall-clock time while P2P devices have unreliable clocks, so the daemon maintains a time-confidence estimate—NTS or Roughtime against configured sources, cross-checked against the median peer offset—and sessions fail explicitly when confidence is insufficient rather than silently expiring or accepting an expired token.



== Platform-Specific Optimization for 10 Gbps Fiber

Assuming 1,200-byte QUIC payloads, 10 Gbps line rate (1.25 GB/s) requires processing roughly 1.04 million packets per second per direction. Per-packet syscalls exhaust CPU below 1 Gbps, as demonstrated by Firefox's UDP stack rewrite in quinn-udp, which raised CPU-bound QUIC benchmarks from \<1 Gbit/s to 4 Gbit/s2. Because OS kernel capabilities diverge sharply across platforms, net-transport-io adapts its datapath per target OS rather than assuming uniform offload support.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 8.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (11.6fr, 19.6fr, 23.7fr, 25.4fr, 19.6fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Platform], [Preferred UDP I/O Path], [Segmentation Offload Status], [TUN Driver & Offload (tun-rs)], [Runtime & Worker Split]),
    [#strong[Linux]], [GSO / GRO (with sendmmsg / recvmmsg fallback)2], [#strong[Full GSO & GRO] (prioritize GSO over sendmmsg)2], [Kernel tun + #strong[TSO/GSO + multi-queue] (author benchmarks: up to 70.6 Gbps sync / 35.7 Gbps async)3], [tokio control + optional compio (io\_uring 5.6+) or dual-thread sync VPN loop3],
    [#strong[Windows]], [WSASendMsg / WSARecvMsg (single datagram / IOCP)2], [#strong[URO & USO disabled] (ARM64/WSL missing segment lengths; driver loss/crash regressions)2], [#strong[Wintun] (wintun-embed DLL, Admin required, no GSO)14], [tokio control + compio (IOCP) / multi-flow QUIC sharding50],
    [#strong[macOS]], [sendmsg / recvmsg (avoiding undocumented sendmsg\_x / recvmsg\_x)2], [#strong[None] (no OS UDP GSO/GRO equivalent)2], [utunN (strips 4-byte BSD header, auto-routing, no GSO)14], [tokio (kqueue) + multi-flow QUIC sharding51],
  )
]



To push multi-gigabit and up-to-10 Gbps throughput across all three platforms despite these OS limits, the transport engine combines four deliberate techniques. First, it applies #strong[multi-flow connection sharding]: an academic 10 Gbit/s QUIC evaluation showed that while netperf UDP (9.74 Gbit/s) and TCP (9.54 Gbit/s) saturate 10 Gbit/s, quinn saturates a single CPU core at 100% and degrades under packet reordering17, and quinn contributor tests noted that when GRO is enabled quinn-udp issues single-packet recvmmsg calls16. For bulk transfers and multi-queue VPNs, the sender stripes chunks across parallel QUIC connections bound to distinct local sockets (matching Firefox's one-socket-per-connection isolation2), distributing AEAD encryption and packet handling across CPU cores. Second, node-daemon pairs a #strong[tokio control plane] (hyper, tonic, noq RPCs) with #strong[completion-based I/O (compio) and synchronous multi-queue VPN workers]: because tokio is readiness-based (epoll/kqueue/undocumented Windows AFD) and cannot natively expose io\_uring or IOCP buffer-ownership ("rent") semantics50, dedicated compio workers handle disk-to-socket io\_uring (Linux 5.6+) and IOCP (Windows) bulk streaming50, while the VPN data plane runs dual-threaded synchronous tun-rs loops with BytesPool—the pattern that yielded tun-rs's peak project benchmark results (70.6 Gbps sync with retransmissions and 31.4–35.7 Gbps async vs. 30.1 Gbps for Go tun, at substantially lower memory than Go's 39–43 MB)3. Note that those tun-rs benchmarks are author-run Linux loopback tests (i7-13700K, 110 Gbps loopback baseline)15, so Windows Wintun and macOS utun throughput will remain lower without GSO/multi-queue. Third, the transport tunes #strong[windows, kernel buffers, and congestion control]: quinn contributor testing on a 2 Gbps internet path showed default stream windows capped transfers at 450 Mbps, while raising stream send and receive windows to 8–16 MiB reached 1 Gbps and increasing Linux rmem\_max to 2,000,000 produced major speedups16. The node scales QUIC windows to 8–16 MiB on high-BDP fiber links, tunes OS socket buffers, enables #strong[BBR] congestion control (supported in quinn and quiche57, with #strong[CUBIC] fallback) to prevent spurious reordering drops from collapsing throughput17, and enables #strong[ECN] marking (supported on roughly 50% of outbound paths in Firefox Nightly telemetry2).



== Constrained-Link Adaptation (10 kbps to 100 Mbps)

Large 16 MiB buffers that sustain 10 Gbps fiber cause bufferbloat and slow recovery on congested 100 Mbps or 10 kbps links. When initial RTT/bandwidth estimates indicate a constrained path, net-transport-proto dynamically shrinks stream receive windows proportionally to measured Bandwidth-Delay Product (BDP), enables #strong[QUIC packet pacing]26 to smooth bursty transmissions over shallow home-router queues, enables payload compression on signed web bundles and CRDT batches, and leverages QUIC's superior resilience on high-latency links—validated in Rust quinn tunneling experiments where QUIC sustained 6.60 Mbps at 1,000 ms latency versus 0.73 Mbps for native TCP (noting that under low loss ≤5%, native TCP remains slightly faster due to tunnel framing overhead)49. Below 10 kbps this adaptation is insufficient and the parcel plane takes over; the boundary is explicit because a 1,200-byte QUIC datagram is already a 32-minute transmission at 5 bps.



== Compression Policy and Random-Access Constraints

Compression belongs to the storage and bundle planes, not the datapath: applying it after AEAD is a no-op, and applying it inside RFC 9221 datagrams or per chat frame buys little while adding a decoder to the trusted path. It is therefore negotiated per artifact—#raw("codec"), #raw("codec_version"), and #raw("frame_size") declared in the signed manifest, with the decoder following the manifest rather than any peer claim—and skipped for payloads whose entropy probe indicates incompressibility.



The default is #strong[zstd] (RFC 8878)107, chosen for frame-independent framing rather than headline ratio: seekable framing lets a 64 KiB range request decode a single frame instead of a multi-megabyte block, which is what the SHA-384 Merkle partial-asset and 16 KiB #raw(".bitfield") resume paths require109. For text-heavy web bundles #strong[brotli] (RFC 7932)108 is preferred, because its built-in static dictionary is tuned to HTML, CSS, and JavaScript and therefore beats a general-purpose codec on exactly the assets a site ships. For small, highly repetitive CRDT batches, a trained zstd dictionary outperforms any general compressor that must warm its model on each object; dictionary training is a build-time step over the workspace's own document types.



Context-mixing and BWT codecs—including the workspace's own #raw("rcn"), whose level #raw("-1") and archive levels are benchmarked first-party against #raw("lz4") and #raw("zstd")111—remain an opt-in archive codec for whole signed artifacts where a 1–4 MiB block granularity is acceptable. They are not the default, for three architectural reasons: their block granularity costs a full-block decode for every range request; per-block model warm-up penalizes the small objects that dominate chat and CRDT traffic; and content-addressed dedupe at 16 KiB chunk groups already removes the cross-file redundancy a global context model would find, so the ratio advantage narrows precisely where this architecture would apply it.



Two constraints are hard. First, compression is never applied to content that mixes attacker-influenced and secret material, because a high-ratio codec in that position is a BREACH-class oracle110; dynamic chat and web responses are excluded, and only signed static bundles are compressed. Second, every decoder is an untrusted-input parser subject to the same fuzz, output-bound, and fail-closed gates as the QUIC and SHA-384 Merkle paths, with an explicit maximum decompressed size per artifact. Compression also sits outside the content-identity boundary: the Merkle tree hashes the plaintext, so recompressing an artifact can never change its root hash.



At E0 compression is mandatory rather than opportunistic, because every byte is 1.6 seconds: static bundles, CRDT batches, and message bodies are compressed before encryption, with the same BREACH exclusion and the same fail-closed decoder gates. The decoder's maximum output size is an airtime budget as much as a memory bound.



= Operating Envelopes: One System from 10 Gbps to 5 bps

The transport sections above extend QUIC and IP down to 10 kbps, but both still assume a link that can carry a 1,200-byte datagram in a reasonable time. At 5 bps that assumption fails, and it fails for reasons that belong to the protocol shape rather than to the driver. The same identity, authorization, content, and control-plane semantics must hold on a 10 Gbps fiber path and on a 5 bps HF or LoRa path; only the transport realization changes. This section defines four operating envelopes, the invariants that cross them, and the constrained plane that makes E0 a first-class deployment rather than a degraded mode.



== Envelope Model

#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 7.2pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (14.2fr, 10.5fr, 12.1fr, 10.5fr, 22.3fr, 18.0fr, 12.4fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Envelope], [Link Rate], [MTU], [RTT], [Transport], [Key Establishment], [Discovery]),
    [#strong[E0 Constrained]], [5 bps – 10 kbps], [64–255 B], [2–600 s], [Parcel (store-and-forward)], [PSK + off-air PQ bootstrap; symmetric ratchet on air], [DODAG + on-demand path request],
    [#strong[E1 Narrowband]], [10 kbps – 1 Mbps], [255–1,200 B], [0.2–5 s], [Parcel + stream], [Session ML-KEM-1024], [DODAG / announce],
    [#strong[E2 Broadband]], [1–100 Mbps], [1,200 B], [20 ms–2 s], [QUIC], [Hybrid PQ], [Announce + DHT],
    [#strong[E3 Fiber]], [100 Mbps – 10 Gbps], [1,200 B (64 KB offload)], [\<20 ms], [QUIC Multipath], [Hybrid PQ], [DHT + multipath],
  )
]



The envelope is selected per path, not per product or per installation. A node with fiber and a LoRa radio runs both; a field sensor runs E0 only; a relay terminates E0 and forwards into E1–E3. The application API does not branch on envelope; only latency, maximum message size, and completion-time expectations do. Profiles A–C apply at E1–E3; Profile D applies at E0.



== Invariants Across Envelopes

#strong[One identity.] A node has one cryptographic identity and one address regardless of which envelope a path uses. The long form (#raw("did:key"), ML-DSA-87) and the short form (an 8-byte handle) are bound by a signed record; the air carries the handle, and the long form travels over a better link or a trust ceremony. A device that moves from LoRa to WiFi does not acquire a second identity.



#strong[One authorization model.] Capability verification happens once per relationship or session; the envelope determines how the grant is carried, not whether it exists. At E0 a grant is an 8-byte handle plus an 8-byte MAC; at E2 it is a full pq-ucan chain bound to the TLS exporter. Revocation is one mechanism with envelope-specific encodings.



#strong[One content model.] Blobs, manifests, CRDT documents, and site bundles have the same hashes and signatures at every envelope. Compression and chunking are negotiated per artifact, not per medium; a tree signed on fiber verifies on LoRa.



#strong[No silent downgrade.] Envelope and cryptographic policy are pinned in the session transcript and surfaced in the UI. A path that cannot meet the required envelope is rejected, not degraded. "Classical transport, PQ end-to-end" is a visible state, not an inference.



#strong[Every feature declares its wire cost.] Each feature carries a per-envelope byte budget; CI fails when a change increases per-message bytes at E0 or per-flow bytes at E3. This is the constrained-plane analogue of the 10 Gbps benchmark gate.



#strong[No lowest-common-denominator design.] E0 concerns never allocate on the E3 path, never shrink E3 windows, and never add a per-message indirection that only E0 needs. Shared layers are bounded by the envelope at the edge; the fast path assumes broadband, and the constrained path assumes scarcity.



== Hard Cutoffs

- #strong[QUIC requires ≥10 kbps and ≤5 s RTT.] A 1,200-byte Initial is 32 minutes at 5 bps; below the cutoff, parcel mode is the only mode.
- #strong[No asymmetric cryptography on the air at E0.] ML-KEM-1024 ciphertext is 42 minutes; an ML-DSA-87 key and signature are 3.2 hours. Signatures and KEMs belong to the trust ceremony, not the link.
- #strong[No DHT below E2.] Kademlia's round trips and refresh traffic are incompatible with a duty-cycled broadcast channel.
- #strong[No per-message capability chain below E2.] A single UCAN chain can exceed an entire short message; E1 may carry a chain per session, E0 never per message.
- #strong[No interactive real-time semantics below E1.] E0 is asynchronous by construction: delivery, not latency, is the contract.
- #strong[No plugin runtime at E0.] Field nodes run the reduced role: node key only, no Wasmtime, no UI, no user identity.



== E0: The Constrained Plane

#strong[Topology and routing.] Hubs and leaves. Hubs are mains-powered, form a backbone DODAG, and aggregate prefixes; leaves attach to one or two parents. Routing uses an RPL-style destination-oriented DAG with a Trickle timer, and the metric is expected transmission count multiplied by airtime cost, not hop count115,116. Flat announce flooding is O(n) transmissions and consumes the control-plane budget beyond a few dozen nodes; the constrained plane therefore never floods announces globally. Local neighbour discovery is broadcast; off-tree destinations are resolved by an on-demand path request with a proof-of-work gate and a cached response. Mobility is a re-attach, not a global re-announce.



#strong[Addressing.] An 8-byte handle identifies a node globally; a 4-byte node identifier is unique within a DAG; a 2-byte service identifier selects the workload. The long identity is never on the air. The handle is derived from the long identity, bound by a signed record, and re-issued under the successor record on rotation. Rotation at E0 happens at a ceremony or over an E1+ link, because proving a new key on the air would require exactly the asymmetric operation the envelope forbids.



#strong[Framing.] A parcel frame carries 24 bytes of overhead: one byte of version, type, and flags; one byte of TTL and hop count; a two-byte link label; a two-byte sequence; and a sixteen-byte authentication tag, with a two-byte counter carried in the payload context. After association, no addresses appear; the label is the route. SCHC-style context compression reduces the header to six bytes on stable links117. The suite fixes a 128-bit tag at E0; there is no truncated-tag mode.



#strong[Key establishment and per-parcel protection.] Peers establish a session during a trust ceremony over USB, local WiFi, QR-carried bundles, or sneakernet. The ceremony carries ML-KEM-1024 and the ML-DSA-87 identity document; nothing from it is repeated on the air. The air carries an HKDF ratchet and AES-256-GCM, with a two-byte counter and a sixteen-byte tag. Forward secrecy is symmetric per parcel; post-quantum forward secrecy is bounded by the rekey interval, which is daily or opportunistic over a better link. The trade is deliberate: an 80-byte per-message ECDH token costs two minutes at 5 bps and buys nothing a ratchet does not.



#strong[Store-and-forward.] Every E0 node is a custody point. Parcels carry a message identifier, source and destination handles, an expiry, a priority, and a custody flag. Hubs store for sleeping leaves; dedupe is by message identifier and a per-source sequence window. Synchronization uses per-source sequence vectors, not Bloom filters: a 1 KB probabilistic summary is 27 minutes of airtime, while a vector for a thousand sources is a few dozen bytes. Sneakernet export and import are first-class: signed, encrypted bundles over removable media, with the same message identifiers and expiry semantics as the air path.



#strong[Bulk transfer.] Bulk uses E0 fountain-codec symbols of 128–256 bytes with a four-byte symbol identifier and no per-symbol MAC; integrity comes from the object hash and the session ratchet, and decoding succeeds from any sufficient subset. The codec is the documented non-interoperable E0 profile, not RFC 6330 RaptorQ (ADR 0014). A 100 KB object is 45 hours at 5 bps regardless of protocol, so the UI reports time-to-complete before the transfer begins, and compression and delta sync are mandatory rather than optional. Objects that cannot fit the budget are handed to sneakernet.



#strong[Energy and regulation.] At E0 the radio dominates the energy budget, not the CPU. Infrastructure nodes may use scheduled receive windows; leaves may sleep for hours, and the protocol tolerates long sleep without keepalive storms. Airtime is a regulated resource: the daemon maintains a transmit ledger, enforces per-region duty-cycle and dwell-time profiles120, and refuses a plan that exceeds them. Energy per delivered byte is a first-class metric alongside airtime per byte.



== Prior Art and What Is Deliberately Not Adopted

Reticulum demonstrates that a medium-agnostic, message-oriented stack can operate at 5 bps on commodity LoRa hardware, with a 500-byte packet format, 16-byte destination hashes, announce-based path discovery, links that cost three packets to establish, and store-and-forward propagation nodes112,113,114. Delay-tolerant networking demonstrates custody transfer at long latency118; RPL and Trickle demonstrate control-plane suppression on lossy low-power links115,116; SCHC demonstrates header compression across constrained links117; fountain codes demonstrate bulk transfer without per-fragment feedback119.



This architecture adopts that economy—small headers, truncated identifiers, links measured in hundreds of bytes, propagation nodes, interface abstraction—and rejects three specific choices. Flat announce flooding is O(n) transmissions and consumes the control-plane budget at 5 bps, so the constrained plane uses a DODAG with prefix aggregation and on-demand path requests. Per-packet ECDH spends roughly 80 bytes on key material and MAC per message, which is two minutes of airtime at 5 bps, so the constrained plane uses an off-air post-quantum bootstrap and a symmetric ratchet on the air. Classical-only cryptography is not acceptable for a system whose identity layer is post-quantum, so ML-KEM-1024 and ML-DSA-87 travel in the trust ceremony and never on the air.



Wire compatibility with Reticulum is explicitly not a goal. The constrained plane is a native part of this stack, sharing identity, capability, content, and control-plane semantics with E1–E3. Interoperability, where it exists, is an import and migration convenience, not an architectural constraint.



= Resilience and Deep-Space Operation

Reachability and throughput are not the only failure modes. A link can be weak (high BER, low SNR), extremely high-latency (seconds to minutes), jittery, or intermittent (scheduled contacts and multi-day blackouts). These are separate from anonymity and from the 10 Gbps path, so they are expressed as a per-path resilience policy rather than a new product.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 9.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (21.6fr, 37.0fr, 41.5fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Mode], [Target], [Core Mechanisms]),
    [#strong[Best effort]], [E2–E3 today], [QUIC, BBR/CUBIC, multipath, 0-RTT, ordinary retransmission],
    [#strong[Contact aware]], [Weak signal, intermittent links, scheduled contacts], [FEC-first, NACK-only ARQ, contact plans, custody, earliest-delivery routing, priority and expiry],
    [#strong[Deep space]], [Earth–Moon and beyond; 2.56 s+ RTT, 14-day blackouts, 10⁻³ BER], [Everything in contact-aware, plus large reordering windows, long-lived leases, no keepalives, no RTT-bound protocols, no real-time full-duplex],
  )
]



#strong[Weak signal.] #raw("net-resilience") estimates SNR and BER, adapts spreading factor, bandwidth, coding rate, frame size, and TX power, and prefers LDPC or E0 fountain-codec parity over retransmission. Control frames are duplicated across paths; bulk objects are erasure-coded across contacts so a failed pass is not a failed transfer.



#strong[High latency.] There is no handshake inside a contact and no keepalive. #raw("net-dtn") carries a signed, versioned contact plan118,121 of #raw("{peer, start, end, rate up/down, delay, jitter, cost, reliability}") and routes on earliest delivery time rather than lowest latency. Parcels carry a creation time, expiry, priority, and custody flag; every relay is a custody point, and custody is explicitly not trust. Live media uses a rate-based stream; everything else is store-and-forward.



#strong[Jitter and intermittency.] Frames are timestamped, reordering windows are large, duplicates are suppressed, and contact windows carry guard times. Path changes use make-before-break, so traffic is queued on the next path before the old one is torn down.



#strong[Moon reference mission.] The design targets 2.56 s RTT, 1–10 Mbps down, 256 kbps–1 Mbps up, 8–12 hours of contact per day, 14 days of far-side blackout, and 10⁻³ BER. The lunar relay is a separate trust domain even when the same organization operates both ends. DSN/LunaNet contact schedules are imported as contact plans; TAI is used for the plan, UTC for humans, and mission time where the relay provides it.



#strong[Time and authority under partition.] UCAN becomes a lease with #raw("not_before") and #raw("not_after"), an offline revocation epoch, and a bounded time-confidence estimate. Revocation bundles travel on the next contact; replay windows are large; keys rotate at contact and rekey opportunistically. The UI reports the time-confidence interval rather than pretending wall-clock expiry is exact.



All of this is first-release scope. There is no deferred phase: the deep-space mode, contact plans, custody, and the lunar reference mission ship with the rest of the system.



= Overlay Routing, Discovery, and Privacy Profiles

Combining capabilities from Holepunch (HyperDHT), Yggdrasil (Ironwood), and I2P/Tor requires separating #strong[reachability] from #strong[anonymity]. No single routing geometry satisfies both 10 Gbps file transfer and traffic-analysis resistance5. Nodes therefore expose four explicit routing profiles governed by application policy and UCAN tokens, with the fourth covering links below 10 kbps.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 8.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (12.6fr, 18.9fr, 27.4fr, 23.9fr, 17.2fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Routing Profile], [Topology & Path Selection], [Performance & Latency Characteristics], [Threat Model & Known Limitations], [Primary Workloads]),
    [#strong[Profile A: Direct / QNT Multipath]], [Direct P2P UDP; Holepunch-model relay used for NAT punching or fallback4], [Multi-gigabit up to 10 Gbps target (hardware/OS bound); 0-RTT resume16], [E2E encrypted; direct peers observe source/dest IP61], [Direct file transfers, trusted Private/Group VPNs, low-latency team chat],
    [#strong[Profile B: Compact Spanning Mesh]], [Ironwood-style soft-state CRDT-Set spanning tree; greedy treespace routing6], [Link- and hop-dependent (user reports show 150 Mbps full-duplex parity with bare WireGuard)61], [E2E encrypted; transit peers observe volume and timing, not content7], [Ad-hoc Group VPNs behind CGNAT, LAN multicast / IBSS Wi-Fi meshes7],
    [#strong[Profile C: Garlic / Onion Mixnet]], [Unidirectional 3-hop inbound/outbound tunnels with garlic bundling (I2P model)5], [High latency: 1–3 s RTT (I2P) or \~200–500 ms (Tor), per project-reported figures5], [Shields endpoint IPs from peers; vulnerable to global passive adversaries and floodfill Sybil/uptime correlation without hardening19], [Anonymous chat, censored-network access, hidden sites],
    [#strong[Profile D: Constrained Parcel]], [Hub/leaf DODAG with Trickle timer and prefix aggregation; on-demand path requests; custody-based store-and-forward], [5 bps–10 kbps; a 40-byte message is \~1.8 min at 5 bps; bulk via fountain codes or sneakernet], [E2E encrypted; every neighbour observes timing, size, and frequency; jamming has no protocol fix], [Messaging, telemetry, low-rate pages, emergency and remote-site communication],
  )
]



At E2 and above, peer discovery and rendezvous run over a Kademlia DHT (net-overlay) modeled on HyperDHT: peers announce under hash(publicKey) (SHA-384) via signed mutable records (mutablePut/mutableGet with monotonic seq counters) and content-addressed immutable records (immutablePut/immutableGet)8. When a laptop or mobile host sleeps, node-daemon executes a single-attempt non-blocking unannounce modeled on HyperDHT's suspend() so unresponsive relays never stall standby47. For #strong[Profile C (Garlic)], to mitigate the Sybil, eclipse, and floodfill uptime-correlation attacks documented in RAID 2013 and 2025 studies against I2P60, net-overlay isolates long-lived guard relays from public floodfills, applies randomized tunnel-build delays60, and supports a Friend-to-Friend (F2F) darknet routing mode restricted to trusted peers (mirroring RetroShare and Hyphanet darknet postures)60. The DHT is never used below E2: its round trips and periodic refresh traffic are incompatible with a duty-cycled broadcast channel. E1 uses announce and path discovery, and E0 uses the DAG described in the operating-envelopes section.



= Application and VPN Subsystems

All seven user-facing workloads (private and group VPNs share a single row below) share the same did:key identity, envelope-selected transport, and pq-ucan authorization engine (ucan/dlg\@1.0.0), eliminating duplicated cryptography and discovery stacks1.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 7.2pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (8.8fr, 13.0fr, 21.3fr, 14.2fr, 26.2fr, 16.5fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Workload], [Primary Transport], [Data & State Engine], [Authorization (pq-ucan)], [Constrained-Link (10 kbps–100 Mbps) Strategy], [E0 (5 bps–10 kbps) Strategy]),
    [#strong[Private & Group VPN]], [tun-rs L3 TUN + QUIC RFC 9221 Datagrams1], [Self-certifying 0200::/7 mesh or DN42-style 172.20.0.0/14 + fd00::/864], [Delegated subnet/prefix & /vpn/forward tokens + revocation13], [1400 B MTU clamping, BBR/pacing, Profile B mesh fallback behind CGNAT3], [Not an E0 workload; E0 nodes run without TUN or VPN policy.],
    [#strong[Direct File Transfers]], [Multi-flow sharded QUIC streams (Profile A)16], [SHA-384 Merkle verified streaming (16 KiB chunk groups; .data/.outboard/.bitfield)], [Ephemeral BlobTicket UCAN scoped to root hash + byte range63], [Byte-exact resume via .bitfield, multi-peer Downloader, hash deduplication], [E0 fountain-codec parcels with explicit time-to-complete; sneakernet above the airtime budget.],
    [#strong[Chat (1:1 & Rooms)]], [QUIC streams (Profiles A/B/C) + garlic bundling5], [Loro CRDT (Fugue + DAG) or Automerge 3 + signed append-only event logs71], [UCAN /msg/send & moderation scopes with short exp bounds63], [Binary delta sync, attachment offload to net-blobs, message batching59], [Asynchronous parcels with batched logs and delivery receipts; authenticity from the session ratchet, with ML-DSA-87 checkpoints exchanged at ceremonies or over E1+.],
    [#strong[Voice & Video]], [PTT and one-way media over QUIC streams during contact (E1+); async media over parcels], [Portable reference voice/video codecs, media bundles with transcript], [UCAN /media/send and /media/receive with per-burst handles], [FEC, jitter buffer, half-duplex enforcement, no full-duplex], [PTT and async notes only; contact windows and store-and-forward; no live media during blackout.],
    [#strong[Websites]], [Local HTTP/3 gateway -\> QUIC streams (Profiles A/B/C)], [Signed CBOR manifest + CRDT database + signed bundles], [Root site did:key delegates write paths via UCAN (sub = owner)63], [Compressed signed archives, SHA-384 Merkle partial asset streaming], [Compressed single-page bundles; manifest signature verified from a ceremony-cached copy; download-time estimate shown before fetch.],
    [#strong[User Services (API)]], [In-process WIT async streams or UDS/Named-Pipe IPC74], [Wasmtime Component Model (WASI 0.3) or tonic/grpc over local IPC76], [Host injects attenuated pq-ucan tokens; zero ambient host access67], [Backpressure-aware StreamReader / DirectDestination streaming74], [Not an E0 workload; field nodes run the reduced role without Wasmtime.],
  )
]



== Private and Group VPNs

net-vpn uses tun-rs to create uniform Layer 3 virtual interfaces across Linux (tunN with CAP\_NET\_ADMIN), macOS (utunN with automatic 4-byte header stripping and route configuration), and Windows (wintun.dll embedded via wintun-embed)14. To prevent routing-loop or clearnet-blackhole failures—a known operational hazard when configuring DN42 WireGuard tunnels without Table = off79—net-vpn isolates overlay prefixes from the host default route. #strong[Private VPNs] link a user's own devices via Profile A point-to-point QUIC datagrams authenticated by ML-DSA-87 keys. #strong[Group VPNs] support two addressing models: an automated Yggdrasil-style 0200::/7 self-certifying IPv6 overlay derived directly from each node's public key7, or a DN42-style segmented topology (172.20.0.0/14 IPv4 /27 subnets and fd00::/8 IPv6 /48–/64 allocations)64. Instead of DN42's centralized Git registry and manual ROA checks80, a group root principal issues pq-ucan delegation chains authorizing specific IP prefixes; every router verifies prefix ownership locally against the UCAN proof chain and gossips short-lived revocation lists. VPNs are an E1+ workload; a 5 bps link cannot carry L3 tunnelling, and field E0 nodes do not run TUN.



== Daemon Workflows and Incoming Requests

The daemon, not the renderer, owns requests, identity policy, transfers, VPN membership, media sessions, and site visibility. A sealed peer workflow channel carries versioned frames with authenticated endpoint identities, hello negotiation, keepalive, rate limits, and a durable idempotent outbox; requests persist actor, recipient, kind, state, expiry, and idempotency key, and clients call named operations through one `WorkflowCall` RPC (usable from `netctl workflow`) while notifications are derived views of request state. Contacts, blocks, and auto-accept are keyed on endpoints; claimed names never grant trust. Transfers wait for recipient acceptance, verify quarantined bytes before promotion, and keep attachment references until the last one is removed. VPN groups are an ML-DSA-87 signed, hash-chained sans-io state machine with owner, administrator, member, grant, and epoch rules; members exchange heads and events over the workflow channel and carry IPv6 packets through a tunnel whose sessions are bound to network, peer, epoch, and fresh nonces, with TUN access mediated by a minimal privileged helper. Media negotiation uses the same workflow channel, while a separate per-user native media process owns codecs and devices, connects over a user-scoped authenticated local socket, shows a capture indicator, and exchanges fragmented per-session encrypted frames with replay protection and playout buffering; the renderer only draws daemon-supplied previews. Sites are signed publications with stable ids and sequence numbers whose publisher enforces visibility and serves each preview from an isolated loopback origin. VPN and media capture stay behind checked-in per-platform gates until packaged-build evidence exists.

== Direct File Transfers

net-blobs implements a verified streaming model informed by iroh-blobs while encapsulating its storage traits internally to shield the application from API churn (iroh-blobs's maintainers designate 0.35 for production stability while 0.103.x undergoes frequent breaking changes)70. Every file is stored as separate .data, .outboard, and .bitfield files down to #strong[16 KiB chunk groups] (16 SHA-384 chunks)34. Separating data from outboard hashes allows zero-copy file reads without rewriting blobs, bounds worst-case Merkle proof overhead to roughly two chunk groups per range request, and lets interrupted 100 Mbps downloads resume at exact 16 KiB boundaries using bounded streaming buffers (such as the 5 MB constant-memory buffer pattern used in agaric)34. At E0 the same root hash verifies an E0 fountain-codec object delivered as parcels; the 16 KiB chunk-group layout is retained for compatibility with E1+ peers, but the constrained wire carries symbols rather than range proofs, and objects that exceed the airtime budget are exported for sneakernet.



== Chat, Websites, and Media

For chat threads and shared application state (net-sync), #strong[Loro] is chosen as the primary CRDT engine because it provides Fugue text conflict-resolution, rich map/list/tree types, and Git-like DAG history, and outperforms Automerge and Yrs in Loro's own native Rust M2 Max benchmarks (0.189 ms decode and 0.416 ms encode on the Automerge paper dataset vs. 3.82 ms / 0.759 ms for Yrs and 506.30 ms / 17.65 ms for Automerge, with compression disabled)73. Secondary ecosystem guides similarly place Loro ahead of Yjs and Automerge on document encode/decode speed and memory footprint72. Because Automerge 3.0 (2025) introduced columnar storage that reduced a Moby Dick-sized document from 700 MB to 1.3 MB and added Peritext rich-text support59—and as Yjs author Kevin Jahns notes, full document load time and memory footprint matter far more than micro-benchmarks of single-character inserts85—net-sync maintains a trait abstraction allowing Automerge 3 or Yrs backends per document type while offloading binary media attachments to net-blobs70. At E0, chat is asynchronous messaging: logs are batched and authenticated by the session ratchet, ML-DSA-87 checkpoints are exchanged at ceremonies or over E1+, CRDT sync is deferred, and delivery receipts replace presence. The document model does not change, only the cadence and the layer at which signatures are verified. For websites (net-web), sites are addressed by post-quantum did:key principals or SHA-384 content hashes rather than secp256k1 keys13. There is no global human-readable site namespace: a site URL is a #raw("p2p://") identifier, resolved by the local HTTP/3 + TLS gateway without consulting public DNS43. Publishers sign CBOR manifests referencing SHA-384 Merkle assets and optional zstd-compressed signed single-file bundles for cold-cache loading on slow links107, and CRDT-backed dynamic tables are gated by UCAN write policies. Optional per-user aliases are stored locally and never transmitted. At E0 a site is a compressed single-page bundle fetched as parcels; the manifest signature is verified from a ceremony-cached copy, the gateway reports the expected download time before the first byte is requested, and the site identifier resolves from a local cache rather than DNS.



== Voice and Video

Media is a first-class workload with three latency classes and no full-duplex class. The default build ships portable reference codecs (ADR 0013); logical identifiers #raw("opus"), #raw("av1"), and #raw("vp9") select those providers and are not bitstream-interoperable Opus, AV1, or VP9 implementations. #strong[Push-to-talk voice] runs during a contact at 6–24 kbps, with packet-loss concealment, explicit "over" signalling, and a channel-busy indicator. #strong[One-way live video] runs during a contact at 1–5 fps and 100 kbps–2 Mbps, with no conversational turn-taking. #strong[Asynchronous voice and video notes] run over parcels at any latency, with the E0 fountain codec, transcripts, thumbnails, priority, and expiry.



Media keys derive from the session ratchet; there is no per-frame signature. Live media is a rate-based stream with a playout buffer sized to RTT plus jitter, and async media is a signed, encrypted bundle with custody. At 2.56 s RTT the UI enforces half-duplex rather than letting users talk over each other, and outside a contact it offers the async path instead of a spinner. During the lunar blackout only the async class is available. Codec policy is deployment data: the portable reference codecs behind the logical #raw("opus")/#raw("av1")/#raw("vp9") identifiers are the defaults; other codecs are provider plugins, not country-specific branches.



== Name Resolution, Kill Switch, and Storage Lifecycle

Site identifiers are DIDs or content hashes, so there is no overlay name to leak to public DNS. #raw("net-resolver") serves per-peer names from a local zone, resolves clearnet through DoQ to explicitly configured upstreams97, applies per-tunnel search domains and scoped resolvers so tunnel traffic cannot resolve through the host's resolver, and takes ownership of #raw("/etc/resolv.conf") or the platform equivalent for the tunnel's lifetime—restoring it on shutdown and after a crash as part of the same reconciliation that repairs routes. A built-in leak test exercises this path and reports its result in diagnostics. At E0 the resolver is a local cache populated during the trust ceremony or over E1+; no name resolution traffic crosses the air.



A private VPN without a kill switch is a routing convenience, so the kill switch is a first-class toggle, on by default for VPN profiles, implemented as firewall state bound to tunnel liveness rather than as a daemon-side refusal to forward. Per-application split tunneling is a platform-tier feature and is described as such: native policy routing on Linux, a Network Extension system extension with its own entitlement and notarization on macOS106, and a Windows Filtering Platform callout on Windows. Presenting it as a transport feature would produce silent leaks on the platforms where it is unavailable. The kill switch is an E1+ feature; E0 nodes have no host default route to protect.



Content-addressed storage and CRDTs grow monotonically unless eviction is designed, and the control plane is where that growth becomes legible. Every blob and document is pinnable and unpinnable by root hash, quotas apply per workload and globally, garbage collection reclaims #raw(".data"), #raw(".outboard"), and #raw(".bitfield") together so a partial download can never orphan its verification data, CRDT documents snapshot and compact on policy rather than on every edit, and eviction is LRU with pin exemptions. Disk accounting is exposed per workload with an explain command, because "what is using 40 GB" is a support question rather than a statistics question. At E0, quotas are airtime quotas as well as disk quotas, and eviction considers the cost of re-fetching an object over the air.



= User-Contributed Services API, Sandboxing, and Local IPC

User-contributed services operate across two isolation tiers depending on privilege and runtime requirements. No plugin runtime is present at E0; field nodes run the reduced role and expose no service surface. Untrusted third-party extensions—such as site backends, chat bots, search indexers, and protocol middleware—run in-process inside #strong[Wasmtime] (v46+) targeting #strong[WASI 0.3] and the #strong[Component Model]76. Using wasmtime::component::bindgen!, the host exposes typed #strong[WIT] worlds (wasi:http/service, wasi:http/middleware, plus custom p2p:service/chat and p2p:service/blobs interfaces)12. WASI 0.3's native async func, stream, and future primitives allow plugins to stream HTTP/3 and file chunks using StreamReader and DirectDestination zero-copy guest buffers74. By default, Wasmtime denies all filesystem, environment, and raw network access76; every capability is exposed as an opaque WIT resource managed in wasmtime::component::ResourceTable12 and authorized via an attenuated pq-ucan token bound to the plugin manifest, reinforced by memory/fuel limits and Wasmtime's in-progress Control-Flow Integrity (CFI) protections against Cranelift JIT bugs88. Native companion daemons or polyglot external services communicate with node-daemon out-of-process over #strong[Local IPC]: #strong[Unix Domain Sockets (UDS)] on Linux and macOS (enforcing filesystem permission ACLs without network-stack exposure) and #strong[Windows Named Pipes] on Windows, unified via the interprocess crate (with Tokio async support)75. Because raw tokio::net::UnixStream alone does not seamlessly unify Windows named pipes for AsyncRead/AsyncWrite75, net-plugins wraps interprocess local sockets under a schema-enforced #strong[gRPC] service via tonic, preserving a clean migration path to Google's official Rust grpc crate (which maintains Tonic codegen compatibility)78.



= GitHub Packaging, CI Verification, and Release Engineering

To ship safely as an open-source GitHub repository across three desktop OSes, the build and verification pipeline enforces strict cryptographic, memory-safety, and performance gates modeled on s2n-quic and tun-benchmark227.



== Multi-Platform Build and Release Checklist

- #strong[Linux Packaging]: Ship binaries with systemd unit templates requesting CAP\_NET\_ADMIN rather than full root, runtime GSO/GRO probing, and feature-gated compio io\_uring support for kernels ≥5.62.
- #strong[macOS Universal Binaries]: Build x86\_64 and aarch64 targets explicitly linking rustls + aws-lc-rs (compensating for Cargo/macOS default TLS lacking PQC as of late 202643), keep fast-apple-datapath (sendmsg\_x/recvmsg\_x) disabled to avoid undocumented syscall breakage2, and configure utunN helper privileges14.
- #strong[Windows MSVC Installer]: Bundle architecture-matched wintun.dll via tun-rs's wintun-embed feature, configure C/NASM build tooling in GitHub Actions for aws-lc-rs, and keep UDP URO/USO disabled pending OS driver fixes2.
- #strong[CNSA 2.0 Release Signing]: Sign binary releases and auto-updater manifests offline using stateful #strong[LMS or XMSS] alongside ML-DSA-87, maintaining monotonic tree-index state in HSM/offline storage so one-time keys are never reused8.
- #strong[Dependency PQC Policy Gate]: Run an automated Cargo.lock check in GitHub Actions that fails builds if any dependency introduces ring, native-tls without PQC, or Round 3 Kyber/Dilithium parameter sets18.
- #strong[Locale and Policy Assets]: Ship Fluent catalogs for the launch locales, bundled fallback fonts, the policy schema, and reference bundles; the release build fails on untranslated strings or a missing locale.



== Eight-Stage Continuous Verification Pipeline

#block(width: 100%, fill: callout-fill, stroke: (left: 2pt + accent), inset: (left: 12pt, right: 10pt, y: 8pt), radius: 2pt)[
  #set par(justify: true, leading: 0.65em, spacing: 0.55em)
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[1.] #strong[NIST KAT & Sanitizer Checks]: Validate all KEM and signature crates against NIST ACVTS test vectors on every PR25, and run sanitizers/miri across unsafe FFI boundaries in tun-rs and net-transport-io14.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[2.] #strong[Property Testing & Formal Verification]: Apply #strong[Bolero] property tests and the #strong[Kani Rust Verifier] across transport control/version negotiation, UCAN attenuation and lease windows (net-auth), SHA-384 Merkle partial bitfield transitions (net-blobs), E0 parcel/SCHC headers, restrict-only policy/config merge, sync codecs, and update manifests/counters27; air fragmentation/reassembly and DTN replay windows are covered by properties and bounded soak tests.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[3.] #strong[Protocol & Packet Fuzzing]: Cover every untrusted wire/parser/state-machine boundary with libFuzzer targets and deterministic smoke corpora—including air-interface framing, VPN/TUN headers, sync objects, update/SBOM JSON, API frames, plugins/resources, and real #raw("noq-proto") packet/coalesced-UDP mutation—and retain seeded corpus/artifacts in scheduled runs27.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[4.] #strong[Deterministic qlog Snapshots]: Assert insta snapshots over qlog event traces (including QUIC Multipath migrations) to detect subtle congestion or hole-punching regressions4.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[5.] #strong[Dual-Envelope Network Benchmarks]: Execute automated Linux network-namespace benchmarks (modeled on tun-benchmark2 with iperf3) validating multi-flow sharding and GSO/GRO throughput toward 10 Gbps line rate alongside lossy 100 Mbps / 200+ ms RTT profiles16.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[6.] #strong[Airtime and Constrained-Channel Verification]: Run a virtual-time airtime simulator over the E0 parcel, DODAG, and store-and-forward paths, asserting per-message byte budgets and duty-cycle compliance; fail the build when a change increases E0 per-message bytes. Exercise a lossy, 10-minute-RTT, 255-byte-MTU channel with a 100+ node DODAG, and measure energy per delivered byte on target hardware. Wall-clock 45-hour transfer tests are prohibited; virtual time is the only way to keep the gate honest.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[7.] #strong[Suite Migration, DTN, Media, and Locale Verification]: Exercise suite v1 alongside a simulated successor suite, asserting no downgrade below the floor and a clean deprecation window. Run a virtual-time DTN simulator with contact plans, 2.56 s RTT, 14-day blackout, 10⁻³ BER, and clock skew; measure PTT MOS and async media delivery; and run pseudo-locale, RTL, and CJK screenshot tests, policy-bundle conformance, and a lint that rejects country enums in the core.]
  #par(hanging-indent: 1.5em)[#text(weight: "bold", fill: accent-dark)[8.] #strong[Commons and Self-Hosting Verification]: Build and run every network role from a clean checkout with no vendor account and no external service; assert zero-relay operation, offline identity, telemetry-disabled functionality, fork-and-rename build, and third-party conformance against published v1 role vectors plus v2 live-service boundary vectors (HTTP/3 gateway, QUIC 0-RTT/control-auth, E0 ceremony/SCHC, DTN custody/replay, media, update, and plugin resources). A dependency without an OSI-compatible licence or a contribution without a DCO sign-off fails the build.]
]



= Control Plane, Configuration, and Lifecycle

The preceding sections specify what the node does on the wire; they do not specify who owns the keys, who may change policy, how a chosen configuration reaches the transport, or how an operator starts, stops, or diagnoses any of it. Those are management-plane concerns, and treating them as CLI flags is the most common reason otherwise sound P2P systems are unshippable. The control plane is therefore specified as a first-class component under one invariant: #strong[the UI is a client, never part of the trusted core.]



== Trust Boundary and Process Model

#raw("netd") is the only privileged process and the only holder of private key material. It owns identity keys, TUN devices, sockets, policy state, and the workload supervisor. It runs as an OS service—a hardened systemd unit under #raw("CAP_NET_ADMIN") with #raw("NoNewPrivileges"), #raw("ProtectSystem=strict"), and a syscall filter on Linux; a LaunchDaemon registered through SMAppService on macOS98; and a Windows service with Wintun provisioned at install time rather than at runtime—so the desktop application never runs elevated. At E0 the daemon also owns the transmit ledger, the regulatory profile, the policy bundle, the contact plan, and the suite registry state, and it refuses to apply a plan that exceeds the airtime budget or violates the bundle.



Every human interface is an unprivileged #raw("net-api") client: the Tauri desktop application, #raw("netctl") on the command line, and remote administration over a mutually authenticated QUIC stream. Because the CLI and the GUI speak the same IDL, they cannot drift; a capability that exists in one exists in the other by construction, and headless deployments need no GUI at all.



Local authority is bound to the peer, not to a port. The daemon listens on a Unix domain socket scoped to the user, or a Named Pipe whose security descriptor is scoped to the user SID, and validates the connecting peer with #raw("SO_PEERCRED"), #raw("LOCAL_PEERCRED"), or #raw("GetNamedPipeClientProcessId"); the client then presents a per-session bearer token issued at launch. Loopback HTTP is disabled by default, because a browser-facing control endpoint on #raw("127.0.0.1") is a DNS-rebinding and CSRF target for every other process on the machine. Where a web UI is required, it is served on loopback with a per-launch token, strict #raw("Origin") checks, and no cookie-based session.



Control-plane authority is itself a UCAN. Each session receives an attenuated admin token minted at daemon start, so every destructive operation carries the same delegation, attenuation, and revocation semantics as peer requests and plugin capabilities. A compromised renderer cannot exceed its session token, "who granted this and can they revoke it" is answerable for configuration changes as it is for file access, and revocation is one mechanism rather than two.



Nodes advertise a role—Desktop, HeadlessRelay, FieldRelay, Appliance, or CI—and the control plane exposes only the authority and surface valid for that role. A relay box has no chat or site UI and no user identity key; a CI node has no persistent identity at all. A #raw("FieldRelay") role runs E0 only, holds a node key and no user identity, and exposes no plugin or site surface. This keeps the blast radius of a misconfigured appliance separate from a developer workstation.



Startup and shutdown follow a crash-only discipline. The daemon takes a single-instance lock, journals its intended network state—interface addresses, routes, resolver configuration, firewall rules—before applying it, and reconciles actual against intended on every boot. This addresses the canonical support failure of P2P VPNs, a daemon that dies and leaves routes behind, by repairing orphaned state automatically and exposing an explicit #raw("netctl doctor --repair").



== Management API (net-api)

#raw("net-api") is a versioned proto3 interface with a JSON transcoding for the webview, defined once and consumed by all three clients. Configuration and API reference documentation are generated from it rather than written separately, removing the usual drift between protocol and manual.



State is pushed, never polled. A single server-streaming #raw("Subscribe") call carries node status, peer and path events including Multipath migration, workload transitions, transfer progress, media state, plugin lifecycle, and a bounded log tail. The stream also carries airtime utilisation, duty-cycle compliance, queue depth, path churn, time-to-complete, suite status, contact windows, and policy provenance. At the 1.04 million packets per second discussed above, polling cannot keep a UI coherent and would itself become a measurable load.



Configuration changes follow plan-then-apply rather than set-and-pray. #raw("Plan") returns a typed diff, the predicted blast radius, and the sessions or tunnels that would be torn down; #raw("Apply") carries the expected configuration generation and fails if the daemon's state moved underneath the client. Plan also reports the predicted airtime cost of the change, the envelopes it affects, and any suite, policy, or contact-plan change it implies. This matters most for routing and VPN changes, which are the canonical way a user cuts themselves off the network—the same class of hazard already noted for DN42 tunnels configured without #raw("Table = off").



Mutating calls are idempotent under a client-supplied key, and long-running operations—tunnel build, plugin start, blob import—return an operation handle with progress and a terminal cause. Because the daemon reconciles toward declared state, a client that disappears mid-apply cannot leave the node half-configured.



== Configuration Model, Provenance, and Plan/Apply

Configuration is declarative: TOML for human authoring, JSON Schema for form generation. Four layers are resolved in order, and a policy layer may restrict but never be loosened by a layer beneath it.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 9.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (28.1fr, 43.9fr, 28.1fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Layer], [Source], [Authority]),
    [1. Compiled defaults], [workspace constants], [developer],
    [2. System policy], [#raw("/etc/netd/policy.toml"), signed deployment policy bundle, MDM profile on macOS, Group Policy on Windows], [administrator / organization],
    [3. User configuration], [per-user profile], [node owner],
    [4. Session overrides], [ephemeral, never persisted], [current client session],
  )
]



#raw("netctl config explain") prints the effective value for a key and the full chain that produced it, which collapses the most expensive support category in any configuration-driven daemon. Because the schema drives both CLI generation and UI form rendering, a new knob appears in both without a second implementation. Policy bundles, suite state, and resilience mode are explained separately: #raw("netctl policy explain") prints the effective bundle and signer; #raw("netctl crypto status") reports active, deprecated, and disabled suites; and #raw("netctl resilience explain") prints the current mode and contact plan.



Secret material never appears in the configuration document. Config references keystore handles, so a configuration file is safe to share, diff, back up, and attach to a bug report, and the daemon resolves handles at use time.



Raw routing profiles are exposed to users only through intent presets—Fast transfer, Private browse, Anonymous, LAN mesh, Field, Deep space—each carrying a plain statement of what it protects and what it exposes. Combinations the architecture cannot honour, such as anonymous routing at multi-gigabit rates, are rejected before the transport attempts them rather than degrading silently. A #raw("Field") preset selects E0, the parcel plane, and the reduced role; combinations that would put a handshake on a 5 bps link are rejected. A #raw("Deep space") preset selects the deep-space resilience mode, a contact plan, and async media; full-duplex media is not offered.



== Workload Lifecycle, Recovery, and Emergency Stop

Three lifecycles are distinguished, because operators conflate them and then file bugs: the node, the workloads inside it, and the individual transfers.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 9.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (35.7fr, 39.8fr, 24.5fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([State], [Meaning], [Exits]),
    [#raw("stopped")], [no resources held], [start],
    [#raw("starting")], [resources allocated, not yet serving], [ready, failed],
    [#raw("running")], [serving traffic], [drain, failed],
    [#raw("draining")], [refusing new work, completing in-flight work], [stopped, failed],
    [#raw("failed(cause)")], [terminal until reset], [reset],
  )
]



Drain has a deadline and reports what remains when it expires. Restart policy is exponential backoff with a crash-loop cap, after which the workload is permanently failed with its cause preserved and copyable; a workload that fails ten times should stop retrying, not spin silently in a log.



Emergency stop is a global control that aborts transfers, tears down tunnels, unannounces DHT records, restores host routing, resolver, and firewall state, and leaves identity intact. It also clears the transmit queue and preserves the regulatory ledger for audit. It is implemented in the supervisor rather than in the workloads, because the button that must always work cannot depend on the component it is stopping.



Service-manager integration carries the same intent: systemd units declare restart and hardening directives, launchd uses #raw("KeepAlive"), and the Windows SCM declares recovery actions. Privileges are requested at install, never escalated at runtime.



== Control Plane UI

The desktop application is a Tauri v2 shell93 hosting a frontend bundle that is also served by #raw("netd --web") for relay appliances and remote administration. The trade-off is explicit: system webviews (WebView2, WKWebView, WebKitGTK) differ in rendering and accessibility and are not a memory-safety boundary, which is precisely why the renderer holds no keys and speaks only #raw("net-api"). A single Playwright suite runs against all three engines.



The surface tracks the architecture rather than the crate graph: Overview (role, active preset, peers, per-path throughput and RTT), Connect (presets with protection explainers plus a cross-envelope Messages composer, store-and-forward status, and history), Peers and Requests (a pending-delegation inbox with effect previews and scoped revocation), Transfers, Sites, Media, Plugins (per-plugin token scope and resource accounting), Network (routes, resolver, kill switch, emergency stop, plan/apply diff), Policy (bundle provenance and suite status), Resilience (mode, contact plan, delivery estimates), Diagnostics (qlog viewer, link-budget view, leak test, support-bundle review/write, doctor, signed update plan/apply, telemetry consent and ingest status, private support-inbox and agent-read controls, fast-path/mesh/resource-transfer/radio diagnostics), Settings (schema-driven forms with provenance), and Docs. Each control is described by the schema-driven API action metadata (scope, confirmation, idempotency, audit, and owning surface) that also drives generated references and completeness checks.



The hardest unsolved interface in this design is capability delegation. The rule adopted here is that a token is never displayed as a token: a delegation appears as an effect preview ("may read files under this hash until 24 h from now"), a provenance chain naming who granted it, and a one-click revoke whose effect is scoped and interruptible. Raw encodings, CIDs, and byte ranges stay behind a developer disclosure.



Peer invitations, blob tickets, and site URLs are exchanged as #raw("p2p://") URLs registered with the OS, so sharing a file or adding a device does not require pasting base32. The tray or menu-bar icon carries connection state—direct, relay, degraded, blocked—because the UI is frequently closed while the daemon runs. Strings are externalized for translation, and every control is reachable by keyboard with an accessible name, since a configuration surface that is unusable is a security surface that gets bypassed.



== Documentation Pipeline

Documentation is built from the repository as a versioned, localized static site, shipped inside the application, and rendered in the in-app docs pane from the same markdown at anchors pinned to the running build; every control carries a contextual help affordance that deep-links to its anchor, so a released binary cannot reference documentation describing a different version. Configuration and API references are generated from the schema and IDL respectively. Operational runbooks—relay operation, identity rotation, orphaned-route recovery, incident response—belong to the same corpus, because they are the documents an operator actually needs at 3 a.m.



== Update, Rollback, and Supply Chain

The signed auto-updater defined in the release checklist is necessary but insufficient: a signature proves who built a binary, not that it is the newest one. Updates therefore carry a monotonic signed version counter stored outside the replaceable installation, so a replayed older-but-validly-signed release is rejected. Channels are explicit (stable, beta, nightly), deltas are verified against the full-release hash, and the updater writes to an inactive slot and switches only after the new daemon passes a post-update health check; failure reverts without operator involvement.



Supply-chain evidence is generated on every release—a CycloneDX SBOM102, SLSA provenance99, #raw("cargo-auditable") metadata101, and #raw("cargo-vet") or #raw("cargo-deny") audits100—alongside the existing policy gate that fails builds introducing ring, native-tls without PQC, or Round 3 parameter sets. Release targets are built reproducibly so a third party can verify that a published artifact corresponds to a tagged commit.



== Observability and Support Bundles

qlog remains the protocol-level source of truth, but at 10 Gbps it is a disk-filling liability, so sampling and rotation are control-plane features rather than debug afterthoughts: snapshots are captured on anomaly—path migration, handshake failure, congestion collapse—and retained under a byte budget. Operational metrics cover per-path RTT, loss, and throughput, post-quantum handshake latency histograms, suite status, contact-window utilisation, media MOS and delivery, plugin CPU, memory, and fuel accounting, and update health, exported over OTLP only when an operator opts in. Support bundles are assembled by a redacting pipeline with a tested denylist that excludes key material, tokens, plaintext payloads, and peer addresses by default, and the bundle is reviewed in the UI before it is written. At E0, qlog is complemented by a transmit ledger and per-parcel airtime accounting; the same sampling and retention budget applies.



= Deployment Policy, Locale, and Portability

The core encodes no jurisdiction. There is no country table, no per-country code path, and no regional crypto profile; the same binary runs everywhere. Local constraints are supplied as a signed, versioned #raw("PolicyBundle"), and providers are pluggable.



#block(width: 100%, inset: (y: 4pt), breakable: true)[
  #set text(size: 9.0pt)
  #set par(justify: false, leading: 0.52em, spacing: 0.4em)
  #table(
    columns: (40.0fr, 60.0fr),
    inset: 6pt,
    stroke: 0.4pt + rule,
    fill: (x, y) => if y == 0 { header-fill } else if calc.odd(y) { stripe } else { white },
    align: left + top,
    table.header([Dimension], [What a Bundle May Constrain]),
    [#strong[Spectrum]], [Bands, power, duty cycle, dwell time, LBT, channel width],
    [#strong[Residency]], [Data classes and the locations where they may be stored or relayed],
    [#strong[Features]], [Which workloads and interfaces are available],
    [#strong[Distribution]], [Update channels, mirrors, packaging metadata, legal notices],
    [#strong[Locale]], [Default language, fallback chain, time zone, units, calendar, collation],
  )
]



Crypto is not a policy dimension. A bundle cannot request a weaker suite; it can only require a newer suite floor. The suite registry is global, and the strict CNSA 2.0 suite is the baseline. Policy can restrict, never loosen; #raw("netctl policy explain") prints the effective value and provenance, and Plan/Apply rejects a plan that violates the bundle. Reference bundles are named by constraint class (#raw("restricted-egress"), #raw("high-duty-cycle"), #raw("deep-space")), not by country, and are data rather than code. The project ships source and reproducible binaries; local packaging, app stores, and filing remain downstream operator responsibilities.



The no-surveillance boundary is explicit: the software does not implement lawful intercept or content inspection. A jurisdiction that requires them is out of scope; the product does not add a hidden backdoor to satisfy it. Operators remain responsible for lawful use, and the project does not certify legality.



#strong[Locale and text.] The UI and documentation are localizable by construction: Fluent125 or ICU MessageFormat with named placeholders, CLDR126 plural and gender rules, ICU4X124 collation and normalization, RTL and bidi isolation, CJK line breaking and segmentation, bundled font fallback, IME-safe input handling, and locale-aware dates, numbers, units, and time zones. The launch set is English, French, Simplified Chinese, Arabic, and Spanish, with a pseudo-locale in CI. Site identifiers are DIDs or hashes, optional aliases are local-only, and Unicode names are normalized to NFC with confusable detection and bidi-control rejection.



= Commons, Licensing, and Governance

A protocol can be open at the client and closed at the network127. The recurring pattern is a public client SDK with closed, metered network services—relays, identity, attestation, telemetry, and the gateway daemon—so the meter sits on the parts that make it a network. This architecture rejects that split. The test is simple: if the maintainers disappeared tomorrow, could a community run every role from published source, with no account and no vendor service? The answer must be yes, and it must be tested.



== Commons Invariants

- #strong[Every role is self-hostable.] Relay, gateway, bootstrap/DHT, transport node, propagation node, identity, update server, telemetry collector, and telemetry ingest each have a published reference implementation under the same licence as the client. A role that exists only as a hosted service is a design defect.
- #strong[No open-core split.] There is no feature required to run a network that is reserved for a paid tier. The gateway, relay, identity, and control-plane daemons are not "enterprise editions."
- #strong[No protocol-level meter.] The protocol has no token, no mandatory paid relay, and no metered identity. Relay operators may set policy; the default path does not require a toll.
- #strong[No mandatory account.] Identity, discovery, and updates work without registration, a vendor account, or a central API.
- #strong[Gateways are untrusted, and zero-gateway is the default.] End-to-end encryption is independent of the path; the mesh works with no relay or gateway present, and that configuration is tested.
- #strong[No central attestation.] Trust anchors are cryptographic and local. Time confidence uses configurable sources; group membership and location claims are not delegated to an operator attestation service.
- #strong[Telemetry is opt-in and endpoint-neutral.] OTLP export goes to any endpoint the operator chooses; disabling telemetry does not disable the product. Support bundles are assembled locally and reviewed before export.



== Licence and Contributions

The client, server, and network daemons are #strong[AGPL-3.0-only]128. The licence is the same for the code that runs on a device and the code that makes it a network; there is no "open client, closed cloud" boundary. The specification and conformance vectors are published under a permissive documentation licence (CC BY 4.0)131 so that any implementation can use them.



Contributions use a #strong[Developer Certificate of Origin]129, not a Contributor Licence Agreement. A DCO sign-off asserts the right to contribute; the contribution goes out under the same licence it came in on. If a commercial licence is offered, it applies only to original code written by the licensor, never to community contributions. There is no relicensing valve.



A dependency licence gate in CI rejects any dependency that is incompatible with AGPL-3.0-only or that introduces a non-OSI licence into the network path. The existing PQC policy gate stays alongside it.



== Specification and Stewardship

The protocol is not the company, and the name is not the protocol. The wire specification, conformance vectors, and reference implementations live in a neutral repository with an open issue tracker. Every role has published vectors, including gateway, relay, bootstrap, propagation, and media; a third-party implementation can prove conformance without asking permission.



The name and marks are held by a neutral steward, not a single vendor. The trademark policy is fork-friendly: a fork may use the code freely but must choose a different name. No contributor is asked to assign copyright, and no future maintainer can close a role by moving it behind a service.



Security disclosure is a public policy with a bounded response window; there is no private "security partner" tier that gets fixes first.



== Distribution and Procurement

Desktop builds are distributed directly and notarized where the OS requires it, not App Store-only. This avoids the AGPL/App Store conflict and keeps the installation path independent of a store operator. If mobile is added, it uses an AGPL-compatible channel (F-Droid, direct, or a deliberate licence exception), and the exception is documented rather than forced by a store.



Procurement for councils, cooperatives, farms, and agencies requires self-hostable server components under an OSI-approved licence, reproducible builds, no account, and offline operation. A deployment that depends on a metered relay, a hosted identity API, or a vendor attestation service does not satisfy this architecture.



== Acceptance Tests

The commons invariants are verified, not asserted:



- Build and run every role from a clean checkout, with no vendor account and no external service; the network functions end to end.
- Two peers connect with zero relays and zero gateways.
- Identity creation, signing, and verification work with no network.
- The full product works with telemetry disabled and with no OTLP endpoint.
- A fork can rename the project, build, and pass the conformance suite under the trademark policy.
- A third-party implementation passes the published conformance vectors.
- CI rejects a dependency with an incompatible licence and a contribution without a DCO sign-off.



None of this is a transport or interoperability requirement. It is a constraint on how the stack is owned and run; the protocol remains the same.



= Threat Model and Open Risks

The adversary discussion is otherwise distributed across the transport, overlay, and plugin sections; consolidating it makes the residual risks explicit rather than implicit.



- #strong[Local unprivileged process.] Can reach #raw("net-api") only by passing peer-credential validation and holding a session token; cannot read key material or mutate policy. Residual risk: any process running as the user can drive the daemon within that user's authority, which is the intended boundary rather than a gap.
- #strong[Compromised renderer.] Holds no keys and speaks only #raw("net-api") with a session-scoped attenuated UCAN; cannot exceed session authority and cannot persist past revocation.
- #strong[Malicious plugin.] Confined to Wasmtime with deny-by-default capabilities and an attenuated token bound to its manifest; memory, fuel, and disk limits bound the blast radius, and CFI protects against JIT escapes.
- #strong[Physical access.] Software-held ML-DSA-87 keys are extractable from an unlocked session; locked keys are protected only by the OS keystore and passphrase. This is stated as a limitation rather than mitigated by marketing.
- #strong[Global passive adversary.] Defeats Profile A by observation and degrades Profile B; Profile C is the only profile with a stated position, and even it remains correlatable without cover traffic.
- #strong[Broadcast medium (E0).] Every neighbour in range observes the timing, size, and frequency of transmissions; content is protected end-to-end, metadata is not. Jamming has no protocol fix and is stated as an availability risk rather than mitigated.
- #strong[Field capture.] An unattended E0 relay holds a node key only, never a user identity key; physical access still yields the node key, and the design does not pretend otherwise.
- #strong[Trust ceremony.] The E0 bootstrap is only as strong as the ceremony; a skipped or TOFU ceremony yields an unauthenticated or no-session state, which the UI must surface.
- #strong[Store-and-forward abuse.] Custody queues are subject to quotas, per-source rate limits, proof-of-work on path requests, and epoch revocation.
- #strong[Long partition.] Revocation and policy updates are delayed by the contact interval; leases, offline revocation epochs, and large replay windows bound the damage without pretending they eliminate it.
- #strong[Custody seizure.] A relay holds ciphertext and metadata; custody is not trust, and seizing a relay does not reveal plaintext but does reveal traffic relationships.
- #strong[Media metadata.] PTT and async media expose who spoke, when, and for how long to any relay; only the content is end-to-end encrypted.
- #strong[Name and locale spoofing.] Homograph, bidi-control, and normalization attacks against site identifiers, aliases, and contact names are rejected or surfaced; Unicode names are normalized and confusable-checked.
- #strong[Downgrade and replay.] Addressed by the monotonic update counter, transcript-bound version and suite selection, an enforced suite floor, and the 0-RTT prohibition on capability-bearing requests.
- #strong[Jurisdictional intercept.] Lawful intercept and content inspection are not implemented. A deployment that requires them is out of scope; the design does not add a hidden backdoor to satisfy it.
- #strong[Product capture.] A future commercial tier could move identity, relays, or gateways behind a metered service; the commons invariants, AGPL/DCO, and clean-room tests are the countermeasure.
- #strong[Sybil and eclipse.] Guard isolation, randomized tunnel builds, and F2F mode bound the damage without eliminating it, consistent with the floodfill uptime-correlation findings already cited.



Open risks that should be tracked as first-class engineering items rather than footnotes:



- noq's maturity relative to upstream quinn, and the cost of tracking the pinned published crates through future QUIC extension drafts.
- libcrux remaining pre-#raw("<0.1") without audited zeroization guarantees, and RustCrypto PQ crates without third-party audit.
- iroh-blobs pre-1.0 API churn behind the storage trait boundary; the wire format is now SHA-384 Merkle, but the storage traits still isolate the upstream API.
- WASI 0.3 and Component Model stabilization timing.
- aws-lc-rs C/assembly build burden on Windows MSVC and on constrained CI runners.
- Webview divergence and accessibility across three platform engines.
- Capability-delegation UX, which no deployed system has fully solved; the effect-preview model above is a design position, not a validated result.
- Post-quantum bootstrap ceremonies and rekey intervals on constrained links; the handshake-size risk is resolved by the E0 design, but ceremony usability is not, and a skipped ceremony turns post-quantum security into theater.
- Suite migration: a successor suite can be deprecated or emergency-disabled mid-deployment, stranding peers below the floor; the 24-month overlap and #raw("netctl crypto status") bound the damage but do not eliminate it.
- Governance drift: a future maintainer could add a CLA or close a network role; the licence, DCO, trademark policy, and clean-room tests are the countermeasure.
- AGPL distribution constraints on mobile stores; desktop direct distribution avoids them, and mobile needs a deliberate AGPL-compatible channel.
- Policy-bundle accuracy: a wrong spectrum, residency, or feature bundle can make a node unreachable or unlawful; bundles are signed, reviewable, and provenance-checked.
- Contact-plan accuracy: DTN delivery estimates degrade if the schedule is wrong; plans are versioned and reconciled against observed contacts.
- Media expectations at 2.56 s: PTT is usable, but users may still expect full-duplex conversation; the UI must set the expectation rather than fail silently.
- Locale coverage and translation quality, especially RTL, CJK, and legal notices; a translated string is not a translated policy.
- Divergence between the fast and constrained wire profiles, mitigated by a shared sans-io core and conformance tests.
- 5 bps testability, mitigated by virtual time and byte-budget gates rather than wall-clock tests; optional author-run energy/timing harnesses record host/board metadata without enforcing universal CI thresholds.
- Lowest-common-denominator regression, mitigated by keeping E3 benchmarks in CI and forbidding E0 concerns on the fast path.
- Regulatory complexity across regions and the risk of a misconfigured transmit ledger.
- Energy claims for E0 that have not been measured on target hardware.
- ML-DSA-87 timing variance under bursty load, and the need to measure it on target hardware rather than trusting early benchmark means.



#heading(numbering: none, level: 1)[Works cited]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[1.] noq, a QUIC implementation in Rust - n0-computer - GitHub, #link("https://github.com/n0-computer/noq")[https:\//github.com/n0-computer/noq]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[2.] Fast UDP I/O for Firefox in Rust - Max Inden, #link("https://max-inden.de/post/fast-udp-io-in-firefox/")[https:\//max-inden.de/post/fast-udp-io-in-firefox/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[3.] GitHub - tun-rs/tun-rs: A cross-platform tun/tap interface infrastructure, #link("https://github.com/tun-rs/tun-rs")[https:\//github.com/tun-rs/tun-rs]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[4.] noq, noq, who's there? - From iroh.computer, #link("https://www.iroh.computer/blog/noq-announcement")[https:\//www.iroh.computer/blog/noq-announcement]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[5.] I2P vs Other Privacy Networks | Docs | EN, #link("https://i2p.net/en/docs/overview/comparison/")[https:\//i2p.net/en/docs/overview/comparison/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[6.] Ironwood - Arceliar - GitHub, #link("https://github.com/Arceliar/ironwood")[https:\//github.com/Arceliar/ironwood]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[7.] Network layer — Yggdrasil - Junkmesh, #link("https://junkmesh.com/architecture/network/")[https:\//junkmesh.com/architecture/network/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[8.] CNSA 2.0 Explained: Algorithms, Timeline and Requirements, #link("https://www.quantumemotion.com/blog/articles/cnsa-2-0-explained")[https:\//www.quantumemotion.com/blog/articles/cnsa-2-0-explained]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[9.] CNSA 2.0 Suite Implementation: A Detailed Walkthrough, #link("https://quantumsecuritydefence.com/insights/cnsa-2-suite-implementation-detailed-walkthrough/")[https:\//quantumsecuritydefence.com/insights/cnsa-2-suite-implementation-detailed-walkthrough/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[10.] How to prepare for the post-quantum cryptography era on AWS, #link("https://builder.aws.com/content/3Mvci0yy38INlXZbtMGCKX756BU/how-to-prepare-for-the-post-quantum-cryptography-era-on-aws")[https:\//builder.aws.com/content/3Mvci0yy38INlXZbtMGCKX756BU/how-to-prepare-for-the-post-quantum-cryptography-era-on-aws]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[11.] rustls post-quantum support - Silastron PQC Tracker, #link("https://pqc.silastron.com/implementations/rustls/")[https:\//pqc.silastron.com/implementations/rustls/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[12.] Using WIT Resources (Rust) - The WebAssembly Component Model, #link("https://component-model.bytecodealliance.org/language-support/using-wit-resources/rust.html")[https:\//component-model.bytecodealliance.org/language-support/using-wit-resources/rust.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[13.] pq\_ucan - Rust - Docs.rs, #link("https://docs.rs/pq-ucan")[https:\//docs.rs/pq-ucan]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[14.] tun\_rs - Rust - Docs.rs, #link("https://docs.rs/tun-rs/latest/x86_64-apple-ios/tun_rs/")[https:\//docs.rs/tun-rs/latest/x86\_64-apple-ios/tun\_rs/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[15.] tun-rs — Rust network library \// Lib.rs, #link("https://lib.rs/crates/tun-rs")[https:\//lib.rs/crates/tun-rs]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[16.] Performance issue on internet · Issue \#2262 · quinn-rs/quinn - GitHub, #link("https://github.com/quinn-rs/quinn/issues/2262")[https:\//github.com/quinn-rs/quinn/issues/2262]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[17.] QUIC(k) Enough in the Long Run? Sustained Throughput, #link("https://publikationen.bibliothek.kit.edu/1000161904/152028985")[https:\//publikationen.bibliothek.kit.edu/1000161904/152028985]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[18.] Which Rust crypto crates support post-quantum algorithms? (rustls, #link("https://www.reddit.com/r/rust/comments/1y0928u/which_rust_crypto_crates_support_postquantum/")[https:\//www.reddit.com/r/rust/comments/1y0928u/which\_rust\_crypto\_crates\_support\_postquantum/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[19.] I2P Explained: Garlic Routing, Tunnels, netDb and How It Differs, #link("https://safeguard.sh/resources/blog/i2p-explained-garlic-routing-tunnels-the-network-database-floodfills-and-how-it-differs-from-tor")[https:\//safeguard.sh/resources/blog/i2p-explained-garlic-routing-tunnels-the-network-database-floodfills-and-how-it-differs-from-tor]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[20.] ML-KEM — Rust crypto library \// Lib.rs, #link("https://lib.rs/crates/ml-kem")[https:\//lib.rs/crates/ml-kem]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[22.] GitHub - celabshq/libcrux: The formally verified crypto library for Rust, #link("https://github.com/celabshq/libcrux")[https:\//github.com/celabshq/libcrux]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[23.] AWS-LC and s2n-tls History and Timeline - Releases, FIPS 140-3, #link("https://hidekazu-konishi.com/entry/aws_lc_and_s2n_tls_history_and_timeline.html")[https:\//hidekazu-konishi.com/entry/aws\_lc\_and\_s2n\_tls\_history\_and\_timeline.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[24.] Make post-quantum cryptography updates routine with AWS-LC, #link("https://aws.amazon.com/blogs/security/make-post-quantum-cryptography-updates-routine-with-aws-lc/")[https:\//aws.amazon.com/blogs/security/make-post-quantum-cryptography-updates-routine-with-aws-lc/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[25.] FIPS 203 and 205 Implementation: C and Rust Library Maturity, #link("https://quantumsecuritydefence.com/insights/fips-203-205-implementation-c-rust-libraries/")[https:\//quantumsecuritydefence.com/insights/fips-203-205-implementation-c-rust-libraries/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[26.] s2n\_quic - Rust - Docs.rs, #link("https://docs.rs/s2n-quic")[https:\//docs.rs/s2n-quic]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[27.] Continuous Integration - s2n-quic Guide, #link("https://aws.github.io/s2n-quic/dev-guide/ci.html")[https:\//aws.github.io/s2n-quic/dev-guide/ci.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[29.] ECDSA secp256k1 Explained: Strengths & Weaknesses - Datawallet, #link("https://www.datawallet.com/crypto/ecdsa-secp256k1-explained")[https:\//www.datawallet.com/crypto/ecdsa-secp256k1-explained]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[30.] holepunchto/hyperdht: The DHT powering Hyperswarm - GitHub, #link("https://github.com/holepunchto/hyperdht")[https:\//github.com/holepunchto/hyperdht]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[31.] rustls: post-quantum support (ML-KEM), #link("https://quantumdeadlines.com/support/rustls")[https:\//quantumdeadlines.com/support/rustls]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[32.] Post-quantum cryptography after 2 December: what security leaders, #link("https://repost.aws/articles/ARngxO3cthTg2XusvRVpnz9g/post-quantum-cryptography-after-2-december-what-security-leaders-should-do-now")[https:\//repost.aws/articles/ARngxO3cthTg2XusvRVpnz9g/post-quantum-cryptography-after-2-december-what-security-leaders-should-do-now]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[33.] Post-quantum cryptography is still safe - Cloudflare Blog, #link("https://blog.cloudflare.com/pq-is-still-safe")[https:\//blog.cloudflare.com/pq-is-still-safe]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[34.] Blob store design challenges - Iroh, #link("https://www.iroh.computer/blog/blob-store-design-challenges")[https:\//www.iroh.computer/blog/blob-store-design-challenges]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[35.] The PQC Algorithms: ML-KEM, ML-DSA, and SLH-DSA Explained, #link("https://evertrust.io/guide/pqc-algorithms/")[https:\//evertrust.io/guide/pqc-algorithms/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[36.] rustls\_provider\_libcrux\_pq - Rust - Docs.rs, #link("https://docs.rs/rustls-provider-libcrux-pq/latest/rustls_provider_libcrux_pq/")[https:\//docs.rs/rustls-provider-libcrux-pq/latest/rustls\_provider\_libcrux\_pq/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[37.] ML-DSA vs SLH-DSA: Signature Sizes, Speed and Use Cases - FIRA, #link("https://www.firaquantumsafe.com/guide/post-quantum-digital-signatures")[https:\//www.firaquantumsafe.com/guide/post-quantum-digital-signatures]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[38.] Post-Quantum Code Signing: LMS, XMSS, ML-DSA or SLH-DSA for, #link("https://iqcdl.org/blog/post-quantum-code-signing-firmware-lms-xmss-ml-dsa")[https:\//iqcdl.org/blog/post-quantum-code-signing-firmware-lms-xmss-ml-dsa]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[39.] A look at the latest post-quantum signature standardization candidates, #link("https://blog.cloudflare.com/another-look-at-pq-signatures/")[https:\//blog.cloudflare.com/another-look-at-pq-signatures/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[40.] Cryptographic signature algorithms: DSA, ECDSA, Ed25519 · GitHub, #link("https://github.com/RustCrypto/signatures")[https:\//github.com/RustCrypto/signatures]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[41.] hbs\_lms - Rust - Docs.rs, #link("https://docs.rs/hbs-lms")[https:\//docs.rs/hbs-lms]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[42.] n0-computer/iroh-blobs | DeepWiki, #link("https://deepwiki.com/n0-computer/iroh-blobs/blob/_contextdev_/n0-computer-iroh-blobs-0bf9b7de39.md")[https:\//deepwiki.com/n0-computer/iroh-blobs/blob/\_contextdev\_/n0-computer-iroh-blobs-0bf9b7de39.md]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[43.] Rust, Post-Quantum Cryptography, and You, #link("https://rustfoundation.org/media/rust-post-quantum-cryptography-and-you/")[https:\//rustfoundation.org/media/rust-post-quantum-cryptography-and-you/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[44.] Official Announcement: Rust, Post-Quantum Cryptography, and You, #link("https://www.reddit.com/r/rust/comments/1yd5ckz/official_announcement_rust_postquantum/")[https:\//www.reddit.com/r/rust/comments/1yd5ckz/official\_announcement\_rust\_postquantum/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[45.] libcrux-ml-kem - Rust Package Registry - Crates.io, #link("https://crates.io/crates/libcrux-ml-kem")[https:\//crates.io/crates/libcrux-ml-kem]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[46.] Benchmarking NIST-Standardised ML-KEM and ML-DSA on ARM, #link("https://arxiv.org/html/2603.19340v3")[https:\//arxiv.org/html/2603.19340v3]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[47.] HyperDHT: DHT for Peer Lookup & Hole Punching | Pear Docs, #link("https://docs.pears.com/p2p/reference/building-blocks/hyperdht/")[https:\//docs.pears.com/p2p/reference/building-blocks/hyperdht/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[48.] Hyperswarm - OpenHaven, #link("https://openhaven.net/protocols/hyperswarm/")[https:\//openhaven.net/protocols/hyperswarm/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[49.] Implementation and Performance Evaluation of TCP over QUIC, #link("https://arxiv.org/html/2504.10054v2")[https:\//arxiv.org/html/2504.10054v2]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[50.] GitHub - compio-rs/compio: A thread-per-core async Rust runtime, #link("https://github.com/compio-rs/compio")[https:\//github.com/compio-rs/compio]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[51.] monoio - Rust - Docs.rs, #link("https://docs.rs/monoio/latest/monoio/")[https:\//docs.rs/monoio/latest/monoio/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[52.] A story of - Compio, #link("https://compio.rs/docs/preface")[https:\//compio.rs/docs/preface]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[53.] tun-rs - crates.io: Rust Package Registry, #link("https://crates.io/crates/tun-rs/2.7.3")[https:\//crates.io/crates/tun-rs/2.7.3]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[54.] 7. Executors and Runtimes - Async Rust: From Futures to Production, #link("https://microsoft.github.io/RustTraining/async-book/ch07-executors-and-runtimes.html")[https:\//microsoft.github.io/RustTraining/async-book/ch07-executors-and-runtimes.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[55.] compio - crates.io: Rust Package Registry, #link("https://crates.io/crates/compio/0.17.0")[https:\//crates.io/crates/compio/0.17.0]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[56.] tun-rs/tun-benchmark2 - GitHub, #link("https://github.com/tun-rs/tun-benchmark2")[https:\//github.com/tun-rs/tun-benchmark2]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[57.] BBR Congestion Controller · Issue \#5457 - quic-go - GitHub, #link("https://github.com/quic-go/quic-go/issues/5457")[https:\//github.com/quic-go/quic-go/issues/5457]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[59.] History of CRDTs (2026): Lamport to Yjs, Automerge, Peritext, #link("https://www.taskade.com/blog/crdt-history")[https:\//www.taskade.com/blog/crdt-history]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[60.] Tor vs I2P: How the Two Anonymous Networks Differ, #link("https://deepstrike.io/blog/tor-vs-i2p")[https:\//deepstrike.io/blog/tor-vs-i2p]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[61.] Whats is Yggdrasil network and why I think it's awesome?, #link("https://mango.vg/post/11")[https:\//mango.vg/post/11]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[62.] RetroShare Feature List - Reddit, #link("https://www.reddit.com/r/retroshare/comments/18vsq5/retroshare_feature_list/")[https:\//www.reddit.com/r/retroshare/comments/18vsq5/retroshare\_feature\_list/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[63.] GitHub - ucan-wg/delegation, #link("https://github.com/ucan-wg/delegation")[https:\//github.com/ucan-wg/delegation]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[64.] Prelude: Connecting to the DN42 Overlay Network - JamieWeb.net, #link("https://www.jamieweb.net/blog/bgp-routing-security-prelude-connecting-to-the-dn42-overlay-network/")[https:\//www.jamieweb.net/blog/bgp-routing-security-prelude-connecting-to-the-dn42-overlay-network/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[65.] DN42 Experimental Network: Intro and Registration (Updated 2022, #link("https://lantian.pub/en/article/modify-website/dn42-experimental-network-2020.lantian/")[https:\//lantian.pub/en/article/modify-website/dn42-experimental-network-2020.lantian/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[66.] Yggdrasil (network) - Wikipedia, #link("https://en.wikipedia.org/wiki/Yggdrasil_(network)")[https:\//en.wikipedia.org/wiki/Yggdrasil\_(network)]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[67.] User Controlled Authorization Network (UCAN) Specification, #link("https://ucan.xyz/specification/")[https:\//ucan.xyz/specification/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[68.] iroh\_blobs::protocol - Rust - Docs.rs, #link("https://docs.rs/iroh-blobs/latest/iroh_blobs/protocol/index.html")[https:\//docs.rs/iroh-blobs/latest/iroh\_blobs/protocol/index.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[69.] Blobs - iroh docs, #link("https://docs.iroh.computer/protocols/blobs")[https:\//docs.iroh.computer/protocols/blobs]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[70.] sync: decide whether iroh-blobs earns a place for attachments and, #link("https://github.com/jfolcini/agaric/issues/4955")[https:\//github.com/jfolcini/agaric/issues/4955]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[71.] Keet is untethering social media from Big Tech - CIO, #link("https://www.cio.com/article/4151267/keet-is-untethering-social-media-from-big-tech.html")[https:\//www.cio.com/article/4151267/keet-is-untethering-social-media-from-big-tech.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[72.] Yjs vs Automerge vs Loro: CRDT Libraries 2026 — PkgPulse Guides, #link("https://www.pkgpulse.com/guides/yjs-vs-automerge-vs-loro-crdt-libraries-2026")[https:\//www.pkgpulse.com/guides/yjs-vs-automerge-vs-loro-crdt-libraries-2026]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[73.] Best CRDT Libraries Updated July 2026 | Real-Time Data Sync Guide, #link("https://velt.dev/blog/top-crdt-libraries-for-real-time-data-sync")[https:\//velt.dev/blog/top-crdt-libraries-for-real-time-data-sync]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[74.] wasmtime::component - Rust, #link("https://docs.wasmtime.dev/api/wasmtime/component/index.html")[https:\//docs.wasmtime.dev/api/wasmtime/component/index.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[75.] interprocess - Rust - Docs.rs, #link("https://docs.rs/interprocess")[https:\//docs.rs/interprocess]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[76.] Wasmtime - The WebAssembly Component Model, #link("https://component-model.bytecodealliance.org/running-components/wasmtime.html")[https:\//component-model.bytecodealliance.org/running-components/wasmtime.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[77.] Performance best practices with gRPC | Microsoft Learn, #link("https://learn.microsoft.com/en-us/aspnet/core/grpc/performance?view=aspnetcore-11.0")[https:\//learn.microsoft.com/en-us/aspnet/core/grpc/performance?view=aspnetcore-11.0]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[78.] Rust Update: gRPC Welcomes Tonic!, #link("https://grpc.io/blog/grpc-welcomes-tonic/")[https:\//grpc.io/blog/grpc-welcomes-tonic/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[79.] WireGuard \~ dn42wiki-ng, #link("https://dn42.cc/wiki/howto/tunnel/wireguard/")[https:\//dn42.cc/wiki/howto/tunnel/wireguard/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[80.] DN42 Part 1: Connecting to the DN42 BGP Mesh | Usman, #link("https://blog.usman.network/posts/dn42-bgp/")[https:\//blog.usman.network/posts/dn42-bgp/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[81.] Getting started \~ dn42wiki-ng, #link("https://dn42.cc/wiki/howto/getting-started/")[https:\//dn42.cc/wiki/howto/getting-started/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[82.] Peering with burble.dn42, #link("https://dn42.burble.com/network/peering/")[https:\//dn42.burble.com/network/peering/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[83.] GitHub - n0-computer/iroh-blobs: Blobs layer for iroh, #link("https://github.com/n0-computer/iroh-blobs")[https:\//github.com/n0-computer/iroh-blobs]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[84.] Native Benchmarks - Loro CRDT, #link("https://loro.dev/docs/performance/native")[https:\//loro.dev/docs/performance/native]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[85.] CRDT Benchmarks - Hacker News, #link("https://news.ycombinator.com/item?id=36030866")[https:\//news.ycombinator.com/item?id=36030866]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[86.] diamond-types vs crdt-benchmarks - compare differences ... - LibHunt, #link("https://www.libhunt.com/compare-diamond-types-vs-crdt-benchmarks")[https:\//www.libhunt.com/compare-diamond-types-vs-crdt-benchmarks]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[88.] Security - Wasmtime, #link("https://docs.wasmtime.dev/security.html")[https:\//docs.wasmtime.dev/security.html]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[89.] Inter-Process Communication (IPC) with Rust on Unix, Linux, and, #link("https://medium.com/@alfred.weirich/inter-process-communication-ipc-with-rust-on-unix-linux-and-macos-6253084819b7")[https:\//medium.com/\@alfred.weirich/inter-process-communication-ipc-with-rust-on-unix-linux-and-macos-6253084819b7]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[90.] Unix Domain Socket on Windows for gRPC connection, #link("https://users.rust-lang.org/t/unix-domain-socket-on-windows-for-grpc-connection/112077")[https:\//users.rust-lang.org/t/unix-domain-socket-on-windows-for-grpc-connection/112077]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[91.] gRPC Basics for Rust Developers - DockYard, #link("https://dockyard.com/blog/2025/04/08/grpc-basics-for-rust-developers")[https:\//dockyard.com/blog/2025/04/08/grpc-basics-for-rust-developers]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[92.] Introducing s2n-quic, a new open-source QUIC protocol ... - AWS, #link("https://aws.amazon.com/blogs/security/introducing-s2n-quic-open-source-protocol-rust/")[https:\//aws.amazon.com/blogs/security/introducing-s2n-quic-open-source-protocol-rust/]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[93.] Tauri v2 documentation, #link("https://v2.tauri.app/")[https:\//v2.tauri.app/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[94.] RFC 7250: Using Raw Public Keys in TLS and DTLS, #link("https://www.rfc-editor.org/rfc/rfc7250")[https:\//www.rfc-editor.org/rfc/rfc7250] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[95.] RFC 8879: TLS Certificate Compression, #link("https://www.rfc-editor.org/rfc/rfc8879")[https:\//www.rfc-editor.org/rfc/rfc8879] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[96.] schemars — JSON Schema generation for Rust, #link("https://docs.rs/schemars")[https:\//docs.rs/schemars] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[97.] hickory-resolver, #link("https://docs.rs/hickory-resolver")[https:\//docs.rs/hickory-resolver] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[98.] SMAppService — Apple Developer Documentation, #link("https://developer.apple.com/documentation/servicemanagement/smappservice")[https:\//developer.apple.com/documentation/servicemanagement/smappservice] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[99.] SLSA provenance specification, #link("https://slsa.dev/spec/v1.0/provenance")[https:\//slsa.dev/spec/v1.0/provenance] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[100.] cargo-vet, #link("https://mozilla.github.io/cargo-vet/")[https:\//mozilla.github.io/cargo-vet/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[101.] cargo-auditable, #link("https://github.com/rust-secure-code/cargo-auditable")[https:\//github.com/rust-secure-code/cargo-auditable] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[102.] CycloneDX Rust (cargo-cyclonedx), #link("https://github.com/CycloneDX/cyclonedx-rust-cargo")[https:\//github.com/CycloneDX/cyclonedx-rust-cargo] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[103.] W3C Decentralized Identifiers (DID) Core, #link("https://www.w3.org/TR/did-core/")[https:\//www.w3.org/TR/did-core/] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[104.] keyring — Rust crate, #link("https://docs.rs/keyring")[https:\//docs.rs/keyring] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[105.] RFC 9000: QUIC — §8.1 Address Validation During Connection Establishment, #link("https://www.rfc-editor.org/rfc/rfc9000")[https:\//www.rfc-editor.org/rfc/rfc9000] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[106.] Network Extension framework — Apple Developer Documentation, #link("https://developer.apple.com/documentation/networkextension")[https:\//developer.apple.com/documentation/networkextension] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[107.] RFC 8878: Zstandard Compression and the application/zstd Media Type, #link("https://www.rfc-editor.org/rfc/rfc8878")[https:\//www.rfc-editor.org/rfc/rfc8878] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[108.] RFC 7932: Brotli Compressed Data Format, #link("https://www.rfc-editor.org/rfc/rfc7932")[https:\//www.rfc-editor.org/rfc/rfc7932] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[109.] Zstandard Seekable Format, #link("https://github.com/facebook/zstd/blob/dev/contrib/seekable_format/zstd_seekable_compression_format.md")[https:\//github.com/facebook/zstd/blob/dev/contrib/seekable\_format/zstd\_seekable\_compression\_format.md] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[110.] BREACH: Reviving the CRIME Attack — Gluck, Harris, Prado, #link("https://breachattack.com/")[https:\//breachattack.com/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[111.] rcn — leveled Rust compressor (first-party workspace project), #link("https://github.com/rinchen/rcn")[https:\//github.com/rinchen/rcn] — \[first-party\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[112.] Reticulum Network Stack manual (v1.6.2), #link("https://reticulum.network/manual/")[https:\//reticulum.network/manual/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[113.] LXMF — Lightweight Extensible Message Format, #link("https://github.com/markqvist/LXMF")[https:\//github.com/markqvist/LXMF] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[114.] RNode Firmware, #link("https://github.com/markqvist/RNode_Firmware")[https:\//github.com/markqvist/RNode\_Firmware] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[115.] RFC 6550: IPv6 Routing Protocol for Low-Power and Lossy Networks (RPL), #link("https://www.rfc-editor.org/rfc/rfc6550")[https:\//www.rfc-editor.org/rfc/rfc6550] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[116.] RFC 6206: The Trickle Algorithm, #link("https://www.rfc-editor.org/rfc/rfc6206")[https:\//www.rfc-editor.org/rfc/rfc6206] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[117.] RFC 8724: SCHC: Generic Framework for Static Context Header Compression and Fragmentation, #link("https://www.rfc-editor.org/rfc/rfc8724")[https:\//www.rfc-editor.org/rfc/rfc8724] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[118.] RFC 9171: Bundle Protocol Version 7, #link("https://www.rfc-editor.org/rfc/rfc9171")[https:\//www.rfc-editor.org/rfc/rfc9171] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[119.] RFC 6330: RaptorQ Forward Error Correction Scheme for Object Delivery, #link("https://www.rfc-editor.org/rfc/rfc6330")[https:\//www.rfc-editor.org/rfc/rfc6330] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[120.] ETSI EN 300 220: Short Range Devices (SRD) operating in the 25 MHz to 1 000 MHz frequency range, #link("https://www.etsi.org/deliver/etsi_en/300200_300299/30022002/")[https:\//www.etsi.org/deliver/etsi\_en/300200\_300299/30022002/] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[121.] RFC 5326: Licklider Transmission Protocol — Specification, #link("https://www.rfc-editor.org/rfc/rfc5326")[https:\//www.rfc-editor.org/rfc/rfc5326] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[122.] RFC 6716: Definition of the Opus Audio Codec, #link("https://www.rfc-editor.org/rfc/rfc6716")[https:\//www.rfc-editor.org/rfc/rfc6716] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[123.] AV1 Bitstream & Decoding Process Specification, #link("https://aomediacodec.github.io/av1-spec/")[https:\//aomediacodec.github.io/av1-spec/] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[124.] ICU4X — Unicode components for Rust, #link("https://icu4x.unicode.org/")[https:\//icu4x.unicode.org/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[125.] Project Fluent — A localization system for natural-sounding translations, #link("https://projectfluent.org/")[https:\//projectfluent.org/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[126.] Unicode CLDR — Common Locale Data Repository, #link("https://cldr.unicode.org/")[https:\//cldr.unicode.org/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[127.] The Protocol Is Not a Company: Open Core Comes to the Mesh — Leo Gaggl, #link("https://gaggl.com/blogs/2026-12-12-the-protocol-is-not-a-company/")[https:\//gaggl.com/blogs/2026-12-12-the-protocol-is-not-a-company/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[128.] GNU Affero General Public License v3.0, #link("https://www.gnu.org/licenses/agpl-3.0.html")[https:\//www.gnu.org/licenses/agpl-3.0.html] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[129.] Developer Certificate of Origin 1.1, #link("https://developercertificate.org/")[https:\//developercertificate.org/] — \[spec\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[130.] Open Source Initiative, #link("https://opensource.org/")[https:\//opensource.org/] — \[primary\]]]

#block(above: 3pt, below: 3pt, width: 100%)[#set par(justify: false, leading: 0.5em, spacing: 0.3em); #set text(size: 8.2pt); #par(hanging-indent: 1.3em)[#text(weight: "bold", fill: accent-dark)[131.] Creative Commons Attribution 4.0 International, #link("https://creativecommons.org/licenses/by/4.0/")[https:\//creativecommons.org/licenses/by/4.0/] — \[spec\]]]



\*Classification note: entries 93–131 are tagged #strong[\[primary\]], #strong[\[spec\]], #strong[\[first-party\]], or #strong[\[vendor-reported\]] where applicable; untagged entries are secondary sources, and the vendor-reported discipline already applied to I2P's self-reported figures applies to them.\*


