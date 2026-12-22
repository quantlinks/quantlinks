# quantlinks

<p align="center">
  <img src="images/logo.jpg" alt="quantlinks logo" width="360">
</p>

A cross-platform, post-quantum peer-to-peer network and service stack in Rust.

quantlinks unifies encrypted chat, direct file transfer, decentralized web hosting
and browsing, private and group VPNs, sandboxed user-contributed services, and
real-time/asynchronous voice and video over a single post-quantum identity,
capability, and transport substrate. The same system is designed to run from
10 Gbps fiber down to 5 bps LoRa, HF, or optical links.

> **Status:** alpha testing; implementation is under active development in
> this repository. APIs, wire behavior, packaging, and configuration may change
> between releases. The architecture is published as the
> [whitepaper PDF](docs/quantlinks-whitepaper.pdf).
>
> **Prototype notice:** This repository contains prototype code. It has not yet
> undergone an independent external security review, and it must not be treated
> as production-hardened or security-audited software.

## Documentation and quick start

- **Documentation site (GitHub Pages):** https://quantlinks.github.io/quantlinks/
- **Feature catalog:** [docs/features.md](docs/features.md)
- **Programs and tooling:** [docs/programs.md](docs/programs.md)
- **Quick start:** [docs/quickstart.md](docs/quickstart.md)
- **Using the app:** [docs/app-guide.md](docs/app-guide.md)
- **Install and upgrade guide:** [docs/install.md](docs/install.md)
- **User guide:** [docs/user-guide.md](docs/user-guide.md)
- **Operator guide:** [docs/operator-guide.md](docs/operator-guide.md)
- **CLI reference:** [docs/cli-reference.md](docs/cli-reference.md)
- **Configuration guide:** [docs/configuration-guide.md](docs/configuration-guide.md)
- **Settings reference:** [docs/settings-reference.md](docs/settings-reference.md)
- **Networking, routing, and VPNs:** [docs/networking-guide.md](docs/networking-guide.md)
- **Content, sync, and media:** [docs/content-guide.md](docs/content-guide.md)
- **Plugins:** [docs/plugins-guide.md](docs/plugins-guide.md)
- **Constrained and DTN operation:** [docs/constrained-guide.md](docs/constrained-guide.md)
- **LoRa radio hardware:** [docs/radio-hardware.md](docs/radio-hardware.md)
- **Identity and capabilities:** [docs/identity-guide.md](docs/identity-guide.md)
- **Observability and diagnostics:** [docs/observability-guide.md](docs/observability-guide.md)
- **Troubleshooting:** [docs/troubleshooting.md](docs/troubleshooting.md)
- **Limits and restrictions:** [docs/limits.md](docs/limits.md)
- **Threat model:** [docs/threat-model.md](docs/threat-model.md)
- **Security policy:** [SECURITY.md](SECURITY.md)
- **Release process:** [docs/release-process.md](docs/release-process.md)

## Design goals

- **One identity, one authorization model, one content model** across every
  transport and operating envelope.
- **Post-quantum by default** — strict CNSA 2.0 suite: ML-KEM-1024,
  ML-DSA-87, AES-256-GCM, SHA-384/SHA-512, and stateful LMS/XMSS for release
  signing. No classical-only fallback on the wire.
- **Envelope-aware transport** — QUIC Multipath on broadband and fiber, a
  sans-io parcel/store-and-forward plane on constrained links, and explicit
  hard cutoffs so the fast path never pays for the constrained path.
- **Selectable routing profiles** — direct/multipath, compact spanning mesh,
  garlic/onion mixnet, and constrained parcel routing, chosen per session by
  policy rather than globally.
- **Explicit management plane** — one privileged daemon owns identity keys,
  TUN devices, sockets, and routing policy; CLI, desktop UI, and plugins are
  unprivileged clients behind a versioned local API.
- **Every feature declares its wire cost** — per-envelope byte budgets are
  enforced in CI alongside benchmarks and cryptographic known-answer tests.

## Architecture at a glance

The repository is a modular Cargo workspace that separates pure, deterministic
protocol state machines (sans-io) from OS-specific I/O and user-facing
subsystems. The table below summarizes the workspace crate map; crates are implemented
incrementally in this repository.

| Layer | Crates | Responsibility |
| --- | --- | --- |
| Cryptography & authorization | `net-crypto`, `net-auth` | Suite registry, identity, AEAD framing, key lifecycle, pq-ucan capabilities |
| Transport | `net-transport-proto`, `net-transport-io`, `net-envelope`, `net-mesh`, `net-resource`, `net-fastpath` | Sans-io QUIC Multipath, adaptive UDP/TUN I/O, per-path envelope selection, identity-addressed mesh packets/paths/forwarding, resumable constrained resource chunk transfer, and mutually authenticated QUIC fast paths with relay rendezvous |
| Constrained & delay-tolerant | `net-constrained`, `net-air`, `net-air-iface`, `net-parcel`, `net-dtn`, `net-resilience` | Parcel routing, airtime/duty-cycle control, radio drivers, custody, store-and-forward, contact plans, FEC/ARQ |
| Overlay & discovery | `net-overlay`, `net-vpn`, `net-media` | DHT records, spanning-tree mesh, garlic multiplexing, L3 TUN, voice/video |
| Content & applications | `net-blobs`, `net-sync`, `net-web`, `net-plugins`, `net-support`, `net-telemetry` | Verified blobs, CRDT sync, signed web bundles, Wasmtime plugin host, private support-inbox reader authorization, and consent-gated public telemetry projection |
| Node & management | `node-daemon`, `net-config`, `net-api`, `net-supervisor`, `net-keystore`, `net-local-ipc`, `net-resolver`, `net-update`, `net-release`, `net-obs`, `net-policy`, `net-verification` | Daemon orchestration, configuration, local API, local IPC, workload supervision, key custody, updates, release tooling, telemetry, policy, conformance verification |
| Clients | `netctl`, `net-ui` | Thin CLI management client and desktop control plane |

### Operating envelopes

| Envelope | Link rate | Transport | Key establishment |
| --- | --- | --- | --- |
| **E0 Constrained** | 5 bps – 10 kbps | Parcel (store-and-forward) | Off-air PQ trust ceremony + symmetric ratchet on air |
| **E1 Narrowband** | 10 kbps – 1 Mbps | Parcel + stream | Session ML-KEM-1024 |
| **E2 Broadband** | 1 – 100 Mbps | QUIC | Hybrid PQ |
| **E3 Fiber** | 100 Mbps – 10 Gbps | QUIC Multipath | Hybrid PQ |

The operating envelope is selected per path, not per product or installation.
A node with fiber and a LoRa radio runs both; a relay terminates E0 and forwards
into E1–E3.

### Routing profiles

| Profile | Topology | Workloads |
| --- | --- | --- |
| **A — Direct / QNT Multipath** | Direct P2P UDP with QAD/QNT hole punching | File transfer, trusted VPNs, low-latency chat |
| **B — Compact Spanning Mesh** | CRDT-set spanning tree | Ad-hoc group VPNs behind CGNAT, LAN meshes |
| **C — Garlic / Onion Mixnet** | 3-hop unidirectional tunnels with garlic bundling | Anonymous chat, censored-network access, hidden sites |
| **D — Constrained Parcel** | Hub/leaf DODAG with trickle timer, custody store-and-forward | Messaging, telemetry, low-rate pages, remote sites |

## Project layout

This workspace is organized around the crate boundaries listed above and is
under active development. The authoritative design specification is the
typeset whitepaper at
[docs/quantlinks-whitepaper.pdf](docs/quantlinks-whitepaper.pdf), built from
Typst source under `docs/whitepaper/`.

- [docs/README.md](docs/README.md) — documentation layout and whitepaper build
- [docs/quickstart.md](docs/quickstart.md) — first-run quick start
- [docs/app-guide.md](docs/app-guide.md) — task-oriented walkthrough of the desktop/web app
- [docs/install.md](docs/install.md) — platform installation, services, and source builds
- [docs/user-guide.md](docs/user-guide.md) — desktop/web UI and CLI workflows
- [docs/operator-guide.md](docs/operator-guide.md) — roles, services, updates, and recovery
- [docs/features.md](docs/features.md) — implemented feature catalog and exposure
- [docs/programs.md](docs/programs.md) — all binaries, defaults, and scripts
- [docs/settings-reference.md](docs/settings-reference.md) — every setting and validation rule
- [docs/networking-guide.md](docs/networking-guide.md) — transport, overlay, resolver, and VPN
- [docs/content-guide.md](docs/content-guide.md) — blobs, sites, sync, and media
- [docs/plugins-guide.md](docs/plugins-guide.md) — plugin manifests, sandbox, and IPC
- [docs/constrained-guide.md](docs/constrained-guide.md) — E0 radio, airtime, custody, and DTN
- [docs/identity-guide.md](docs/identity-guide.md) — custody, capabilities, and sessions
- [docs/observability-guide.md](docs/observability-guide.md) — telemetry, diagnostics, and bundles
- [docs/limits.md](docs/limits.md) — consolidated limits and restrictions
- [docs/threat-model.md](docs/threat-model.md) — residual risks and non-claims
- [docs/cli-reference.md](docs/cli-reference.md) — command-line entrypoints
- [docs/configuration-guide.md](docs/configuration-guide.md) — config/policy/provenance
- [docs/troubleshooting.md](docs/troubleshooting.md) — diagnostics and common failures
- [docs/decisions/](docs/decisions/) — architecture decision records
- [docs/roles.md](docs/roles.md) — node roles and self-hostable network roles
- [docs/api-reference.md](docs/api-reference.md) — generated proto3 management API reference
- [crates/net-ui/README.md](crates/net-ui/README.md) — shared control-plane frontend, web bridge, and Tauri v2 shell
- [docs/release-process.md](docs/release-process.md) — cutting releases, draft publication, release notes, and local fallback
- [docs/release-engineering.md](docs/release-engineering.md) — reproducible builds, packaging, release signing, SBOM/SLSA supply chain, and docs pipeline
- [docs/runbooks/](docs/runbooks/) — relay operation, identity rotation, orphaned-route recovery, and incident response
- [packaging/](packaging/) — OS service-manager assets and Linux/macOS/Windows release build scripts for `netd`
- [docs/update-signing.md](docs/update-signing.md) — offline/HSM release signing and monotonic update policy
- [docs/verification.md](docs/verification.md) — eight-stage continuous verification, benchmarks, and commons acceptance
- [docs/vectors/](docs/vectors/) — published CC BY 4.0 role conformance vectors
- [GOVERNANCE.md](GOVERNANCE.md) — project governance and commons invariants
- [CONTRIBUTING.md](CONTRIBUTING.md) — DCO sign-off and contribution workflow
- [SECURITY.md](SECURITY.md) — vulnerability disclosure policy

## Building

The Rust workspace is populated and under active development. The toolchain is
pinned in `rust-toolchain.toml`.

```sh
cargo build --workspace
cargo test --workspace --all-targets --all-features
cd crates/net-ui/web && npm ci && npm run build && npm run typecheck && cd ../../..
./scripts/lint.sh
```

The GitHub Pages documentation site is built from `docs/` by
`quantlinks-docs` and deployed by `.github/workflows/pages.yml` to
https://quantlinks.github.io/quantlinks/. Reproducible desktop builds require
the frontend bundle (`crates/net-ui/web/dist/index.html`) first; build it with
`cd crates/net-ui/web && npm ci && npm run build` before running
`scripts/release/verify-reproducible.sh`.

### Local development build, run, and cleanup

Use `scripts/dev.sh` to build or run the current development branch without
installing release artifacts. Development state lives under `.dev/` (ignored by
git):

```sh
./scripts/dev.sh                        # build everything, run netd desktop web, open browser
./scripts/dev.sh build                  # frontend + all workspace binaries (debug)
./scripts/dev.sh build --release        # optimized binaries
./scripts/dev.sh build --desktop        # also build the Tauri desktop shell
./scripts/dev.sh run --no-build -- --once
./scripts/dev.sh stop                   # stop a dev web netd and clear stale lock/socket
./scripts/dev.sh desktop                # build and run the Tauri desktop shell
./scripts/dev.sh clean --dry-run        # preview generated/test artifacts to remove
./scripts/dev.sh clean                  # remove .dev/, test output, fuzz corpus, caches
./scripts/dev.sh clean --all            # also remove target/, node_modules/, generated outputs
```

With no command, `dev.sh` builds the frontend and every workspace binary, prints
the absolute `netd` path, and runs `netd --role desktop --web --web-port 9443
--state-dir .dev/state-desktop`, prints the authenticated per-launch web URL
with its `#token=...` fragment, and opens it in the default browser. Use
`--no-open` to print only; Ctrl-C or `./scripts/dev.sh stop` exits.
`run` accepts `--role`, `--web-port`, `--no-web`, `--state-dir`, or netd flags
after `--`. `clean` only removes known generated/local paths and prints the
remaining git status so untracked source changes are never deleted implicitly.

## Development checks

All lint and security gates run locally through one script:

```sh
./scripts/lint.sh          # all gates except ui and live-e2e
./scripts/lint.sh rust     # fmt, clippy, rustdoc, tests
./scripts/lint.sh ast-grep # structural Rust policy rules
./scripts/lint.sh semgrep  # supply-chain, workflow, secret-logging rules
./scripts/lint.sh deny     # advisories, licenses, bans, sources
./scripts/lint.sh typos    # spell-check
./scripts/lint.sh secrets  # gitleaks
./scripts/lint.sh whitepaper # rebuild PDF and verify it matches source
./scripts/lint.sh assets   # service-manager and release packaging assets
./scripts/lint.sh docs     # localized docs site, generated references, policy/runbooks
./scripts/lint.sh policy   # dependency-policy, country-branch, and policy/vector checks
./scripts/lint.sh kani     # Kani/MSRV compatibility and proofs if installed
./scripts/lint.sh ui       # frontend build, typecheck, Playwright/axe/CSP suites
./scripts/lint.sh live-e2e # Playwright against a live loopback netd --web server
./scripts/lint.sh shell    # shellcheck
```

Toolchain: pinned in `rust-toolchain.toml`; lint strictness lives in
`Cargo.toml` (`[workspace.lints]`) and `clippy.toml`. Every crate must inherit
them with `[lints] workspace = true`.

Install the pre-commit hook once per clone:

```sh
./scripts/install-hooks.sh
```

## License

- Code, including client, server, daemon, and network roles: **AGPL-3.0-only**
  (see [LICENSE](LICENSE)).
- Documentation, architecture whitepaper, specification, and conformance
  vectors: **CC BY 4.0** (see [LICENSE-DOCS](LICENSE-DOCS)).
- Contributions require a DCO sign-off; see [CONTRIBUTING.md](CONTRIBUTING.md).


## Self-hostable roles and packaging

See [`docs/roles.md`](docs/roles.md) for runnable role entrypoints and service
assets, and [`packaging/README.md`](packaging/README.md) /
[`docs/release-engineering.md`](docs/release-engineering.md) for Linux, macOS,
and Windows desktop/installer/distribution details.


## Documentation site

The localized, versioned static documentation site is checked into `docs/site/`
and deployed to GitHub Pages at
https://quantlinks.github.io/quantlinks/ whenever `main` updates. It contains
the home page, quick start, install guide, user guide, operator guide, CLI
reference, configuration guide, troubleshooting guide, API/config references,
features, programs, settings, networking, content, plugins, constrained
operation, identity, observability, limits, roles, policy, update signing,
release process, release engineering, threat model, verification, security
policy, documentation guide, runbooks, and the in-app UI guide in English,
French, Simplified Chinese, Arabic, and Spanish.
The site is generated locally with:

```sh
cargo run --locked -p net-release --bin quantlinks-docs -- build --root . --output docs/site --write
./scripts/lint.sh docs
```
