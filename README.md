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

> **100% volunteer-run project.** quantlinks is designed, coded, tested,
> translated, documented, and supported entirely by unpaid volunteers in their
> spare time. There is no company or paid staff behind it. Response times on
> issues and pull requests depend on volunteer availability, and every
> contribution helps: bug reports, testing on real radios, translations, docs,
> and code. See [CONTRIBUTING.md](CONTRIBUTING.md), ask questions in
> [GitHub Discussions](https://github.com/quantlinks/quantlinks/discussions),
> or check [SUPPORT.md](SUPPORT.md).

For everyone, everywhere. We welcome community participation and collaboration
in the development of this project!

> **Status:** alpha testing; implementation is under active development in
> this repository. APIs, wire behavior, packaging, and configuration may change
> between releases. The architecture is published as the
> [whitepaper PDF](docs/quantlinks-whitepaper.pdf).
>
> **Prototype notice:** This repository contains prototype code. It has not yet
> undergone an independent external security review, and it must not be treated
> as production-hardened or security-audited software.

## Install and run

Download the release artifact for your platform from the GitHub releases page
and install it like any other system application:

- **Linux:** install the `.deb` (`sudo dpkg -i quantlinks_*.deb`) or `.rpm`,
  or unpack the tarball into `/opt/quantlinks`. The package installs `netd`,
  `netctl`, `quantlinks-desktop`, role binaries, and hardened systemd units.
- **macOS 13+:** open the `.dmg`, copy `Quantlinks.app` to `/Applications`, and
  launch it from Applications. The app bundle includes the daemon, CLI, role
  binaries, and LaunchDaemon registration helper.
- **Windows:** run the NSIS installer
  (`quantlinks-*-installer.exe`). It installs the desktop app, the
  `quantlinks-netd` SCM service, `p2p://` link handling, `netctl`, role
  binaries, and Wintun.

The desktop app connects to a node running with the same
`--state-dir`/`--role`. Start the installed service (or a user node), then
launch **Quantlinks**:

```sh
# Linux service (installed package) or your user node
sudo systemctl enable --now quantlinks-netd
netd --role desktop --state-dir "$HOME/.local/share/quantlinks"
quantlinks-desktop --state-dir "$HOME/.local/share/quantlinks" --role desktop
```

The browser-based loopback admin is available with `netd --web --web-port 9443`
using the per-launch URL helper in the [quick start](docs/quickstart.md).
Follow the built-in **Guided setup** wizard on first launch to create node key
handles, pick 10 Gbps fiber/NAT/peer-discovery defaults, review the config
plan, and share a QR pairing link — no terminal or manual config editing is
required.

To produce the same production packages from a source checkout, use the
packaging scripts:

```sh
./packaging/linux/build-release.sh        # Linux tarball + .deb/.rpm
./packaging/macos/build-universal.sh      # Quantlinks.app + .dmg/.zip
pwsh ./packaging/windows/build-release.ps1 -WintunDllPath C:\path\to\wintun.dll -RequireInstaller
```

See the [quick start](docs/quickstart.md) and [install guide](docs/install.md)
for platform details and verification steps. The **Quick start** and **Using
the app** guides target installed releases; contributors who want to build and
run the current branch with isolated state can use the development workflow in
[CONTRIBUTING.md](CONTRIBUTING.md#prepare-your-environment) (`scripts/dev.sh`).

Want to see two nodes exchange a message immediately with installed or release
binaries?

```sh
./scripts/demo/two-node-message.sh
```

Then read the [two-node walkthrough](docs/two-node-tutorial.md) for what
happened and how to try the same flow in the control plane.

![quantlinks desktop and web control plane overview](docs/assets/screenshots/overview.png)

- [Use-case guides](docs/use-cases.md)
- [Mesh network setup with RNode and KISS modems](docs/mesh-network-guide.md)

## Documentation

**New here?**

- **[Documentation site (GitHub Pages)](https://quantlinks.github.io/quantlinks/)** — searchable, localized, versioned docs.
- **[Quick start](docs/quickstart.md)** — install, run from source, and verify a local node.
- **[Two-node walkthrough](docs/two-node-tutorial.md)** — run two local nodes and deliver a first message.
- **[Using the app](docs/app-guide.md)** — step-by-step desktop and web control-plane workflows.
- **[Install and upgrade](docs/install.md)** — packages, platform integration, source builds, and reproducibility.
- **[Getting help](SUPPORT.md)** — where to ask questions, report bugs, and disclose vulnerabilities.

**Guides and reference**

- [User guide](docs/user-guide.md) — UI surfaces, CLI workflows, privacy defaults, and day-to-day use.
- [Operator guide](docs/operator-guide.md) — roles, services, updates, telemetry, recovery, and emergency stop.
- [CLI reference](docs/cli-reference.md) — `netctl`, `netd`, role binaries, and tooling flags.
- [Configuration guide](docs/configuration-guide.md) — layered config, policy bundles, provenance, and plan/apply.
- [Settings reference](docs/settings-reference.md) — every setting and validation rule.
- [Networking, routing, and VPNs](docs/networking-guide.md) — envelopes, transport, routing profiles, resolver, and VPN.
- [Content, sync, and media](docs/content-guide.md) — blobs, `p2p://` sites, CRDT sync, and media.
- [Plugins](docs/plugins-guide.md) — plugin manifests, sandbox, tokens, limits, and IPC.
- [Constrained and DTN operation](docs/constrained-guide.md) — E0 radio, airtime, custody, and contact plans.
- [LoRa radio hardware](docs/radio-hardware.md) — flash RNode/KISS firmware and configure boards.
- [Identity and capabilities](docs/identity-guide.md) — custody, suite lifecycle, pq-UCAN capabilities, and sessions.
- [Observability and diagnostics](docs/observability-guide.md) — telemetry, diagnostics, support bundles, and emergency stop.
- [Feature catalog](docs/features.md) — implemented features, exposure, and restrictions.
- [Programs and tooling](docs/programs.md) — binaries, defaults, and scripts.
- [Roles](docs/roles.md) — node roles and self-hostable network roles.
- [Policy and envelopes](docs/policy.md) — envelope cutoffs, wire budgets, and policy schema.
- [Limits and restrictions](docs/limits.md) — consolidated limits and non-goals.
- [API reference](docs/api-reference.md) — generated proto3 management API reference.
- [Configuration reference](docs/config-reference.md) — generated from the `net-config` JSON Schema.

**Project, security, and operations**

- [Threat model](docs/threat-model.md) — residual risks and non-claims.
- [Security policy](SECURITY.md) — vulnerability disclosure and scope.
- [Verification](docs/verification.md) — continuous verification gates, conformance vectors, and benchmarks.
- [Documentation guide](docs/README.md) — documentation layout, whitepaper build, and localized docs site.
- [Runbooks](docs/runbooks/) — relay operation, identity rotation, orphaned-route recovery, and incident response.
- [Architecture decisions](docs/decisions/) — ADRs for lasting architecture, licence, and governance decisions.
- [Conformance vectors](docs/vectors/) — published CC BY 4.0 role conformance vectors.
- [Release process](docs/release-process.md) and [release engineering](docs/release-engineering.md) — cutting releases, reproducible builds, signing, and supply chain.
- [Update signing](docs/update-signing.md) — offline/HSM release signing and monotonic update policy.
- [Governance](GOVERNANCE.md), [maintainers](MAINTAINERS.md), [roadmap](ROADMAP.md), [contributing](CONTRIBUTING.md), [support](SUPPORT.md), and [trademark](TRADEMARK.md).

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
protocol state machines (sans-io) from OS-specific I/O and user-facing subsystems.
The table below summarizes the workspace crate map; each crate has a short
README with its responsibilities, key modules, and test command. The
authoritative design specification is the typeset whitepaper at
[docs/quantlinks-whitepaper.pdf](docs/quantlinks-whitepaper.pdf), built from
Typst source under `docs/whitepaper/`.

| Layer | Crates | Responsibility |
| --- | --- | --- |
| Cryptography & authorization | [`quantlinks-net-crypto`](crates/net-crypto/README.md), [`quantlinks-net-auth`](crates/net-auth/README.md) | Suite registry, identity, AEAD framing, key lifecycle, pq-UCAN capabilities |
| Transport | [`quantlinks-net-transport-proto`](crates/net-transport-proto/README.md), [`quantlinks-net-transport-io`](crates/net-transport-io/README.md), [`quantlinks-net-envelope`](crates/net-envelope/README.md), [`quantlinks-net-mesh`](crates/net-mesh/README.md), [`quantlinks-net-resource`](crates/net-resource/README.md), [`quantlinks-net-fastpath`](crates/net-fastpath/README.md) | Sans-io QUIC Multipath, adaptive UDP/TUN I/O, per-path envelope selection, identity-addressed mesh packets/paths/forwarding, resumable constrained resource chunk transfer, and mutually authenticated QUIC fast paths with relay rendezvous |
| Constrained & delay-tolerant | [`quantlinks-net-constrained`](crates/net-constrained/README.md), [`quantlinks-net-air`](crates/net-air/README.md), [`quantlinks-net-air-iface`](crates/net-air-iface/README.md), [`quantlinks-net-parcel`](crates/net-parcel/README.md), [`quantlinks-net-dtn`](crates/net-dtn/README.md), [`quantlinks-net-resilience`](crates/net-resilience/README.md) | Parcel routing, airtime/duty-cycle control, radio drivers, custody, store-and-forward, contact plans, FEC/ARQ |
| Overlay & discovery | [`quantlinks-net-overlay`](crates/net-overlay/README.md), [`quantlinks-net-vpn`](crates/net-vpn/README.md), [`quantlinks-net-media`](crates/net-media/README.md) | DHT records, spanning-tree mesh, garlic multiplexing, L3 TUN, voice/video |
| Content & applications | [`quantlinks-net-blobs`](crates/net-blobs/README.md), [`quantlinks-net-sync`](crates/net-sync/README.md), [`quantlinks-net-web`](crates/net-web/README.md), [`quantlinks-net-plugins`](crates/net-plugins/README.md), [`quantlinks-net-support`](crates/net-support/README.md), [`quantlinks-net-telemetry`](crates/net-telemetry/README.md) | Verified blobs, CRDT sync, signed web bundles, Wasmtime plugin host, private support-inbox reader authorization, and consent-gated public telemetry projection |
| Node & management | [`quantlinks-node-daemon`](crates/node-daemon/README.md), [`quantlinks-net-config`](crates/net-config/README.md), [`quantlinks-net-api`](crates/net-api/README.md), [`quantlinks-net-supervisor`](crates/net-supervisor/README.md), [`quantlinks-net-keystore`](crates/net-keystore/README.md), [`quantlinks-net-local-ipc`](crates/net-local-ipc/README.md), [`quantlinks-net-resolver`](crates/net-resolver/README.md), [`quantlinks-net-update`](crates/net-update/README.md), [`quantlinks-net-release`](crates/net-release/README.md), [`quantlinks-net-obs`](crates/net-obs/README.md), [`quantlinks-net-policy`](crates/net-policy/README.md), [`quantlinks-net-verification`](crates/net-verification/README.md) | Daemon orchestration, configuration, local API, local IPC, workload supervision, key custody, updates, release tooling, telemetry, policy, conformance verification |
| Clients | [`quantlinks-netctl`](crates/netctl/README.md), [`quantlinks-net-ui`](crates/net-ui/README.md) | Thin CLI management client and desktop control plane |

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

## Building

The Rust workspace is pinned by `rust-toolchain.toml`. Before building, confirm
you have Rust via `rustup`, Node.js 24 + pnpm, and Python 3; run
`./scripts/check-dev-tools.sh --core` for a quick check, and see
[install.md](docs/install.md#build-from-source) for platform prerequisites.

```sh
cargo build --workspace
cargo test --workspace --all-targets --all-features
cd crates/net-ui/web && pnpm install --frozen-lockfile && pnpm run build && pnpm run typecheck && cd ../../..
./scripts/lint.sh
```

Production packaging scripts build the same artifacts documented in the
[install guide](docs/install.md):

```sh
./packaging/linux/build-release.sh       # Linux tarball + .deb/.rpm when tools exist
./packaging/macos/build-universal.sh     # macOS universal app + .dmg/.zip
pwsh ./packaging/windows/build-release.ps1 -WintunDllPath C:\path\to\wintun.dll -RequireInstaller
./scripts/release/smoke-package.sh dist/linux
```

Contributor-only development builds and isolated local state are covered in
[CONTRIBUTING.md](CONTRIBUTING.md#prepare-your-environment); `scripts/dev.sh`
is a development helper and is not part of the installed production workflow.

Reproducible desktop builds require the frontend bundle
(`crates/net-ui/web/dist/index.html`) first; build it with
`cd crates/net-ui/web && pnpm install --frozen-lockfile && pnpm run build` before running
`scripts/release/verify-reproducible.sh`.

### Command locations

- **Staged release build:** packaging scripts write installable artifacts and
  binaries under `dist/` (for example `dist/linux/bin/netd`,
  `dist/linux/bin/netctl`, and `dist/macos/Quantlinks.app`).
- **Unpacked archive:** use the `bin/` directory inside the archive (for
  example `tar -xzf quantlinks-*.tar.gz` then `/opt/quantlinks/bin/netd`).
- **Linux package:** binaries are installed under `/usr/bin`.
- **macOS app:** binaries live inside `Quantlinks.app/Contents/MacOS/`.
- **Windows installer:** binaries live under `%PROGRAMFILES%\quantlinks\`.

Examples in the docs use bare command names once they are on your `PATH`; see
the [quick start](docs/quickstart.md#where-the-commands-live) for platform
details.

## Development checks

All lint and security gates run locally through one script. Contributor tool
requirements and install hints are in
[CONTRIBUTING.md](CONTRIBUTING.md#prepare-your-environment); check them first
with `./scripts/check-dev-tools.sh --lint`.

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

Lint strictness lives in `Cargo.toml` (`[workspace.lints]`) and `clippy.toml`.
Every crate must inherit them with `[lints] workspace = true`. Install the
pre-commit hook once per clone:

```sh
./scripts/install-hooks.sh
```

## Self-hostable roles and packaging

See [`docs/roles.md`](docs/roles.md) for runnable role entrypoints and service
assets, and [`packaging/README.md`](packaging/README.md) /
[`docs/release-engineering.md`](docs/release-engineering.md) for Linux, macOS,
and Windows desktop/installer/distribution details.

## Documentation site

The localized, versioned static documentation site is checked into `docs/site/`
and deployed to GitHub Pages at https://quantlinks.github.io/quantlinks/
whenever `main` updates. It contains the home page, quick start, two-node
tutorial, install guide, user guide, operator guide, CLI reference,
configuration guide, troubleshooting guide, API/config references, features,
programs, settings, networking, content, plugins, constrained operation,
identity, observability, limits, roles, policy, update signing, release process,
release engineering, threat model, verification, security policy, documentation
guide, runbooks, and the in-app UI guide in English, French, Simplified Chinese,
Arabic, and Spanish.

The site is generated locally with:

```sh
cargo run --locked -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --write
./scripts/lint.sh docs
```

## Getting help and contributing

- Questions, usage problems, and design discussions: see
  [SUPPORT.md](SUPPORT.md) or [GitHub Discussions](https://github.com/quantlinks/quantlinks/discussions).
- Bugs and feature requests: use the [issue templates](.github/ISSUE_TEMPLATE/).
- Security vulnerabilities: report privately through the [security policy](SECURITY.md).
- Contributions: follow [CONTRIBUTING.md](CONTRIBUTING.md); commits require a
  Developer Certificate of Origin sign-off (`git commit -s`).

## License

- Code, including client, server, daemon, and network roles: **AGPL-3.0-only**
  (see [LICENSE](LICENSE)).
- Documentation, architecture whitepaper, specification, and conformance
  vectors: **CC BY 4.0** (see [LICENSE-DOCS](LICENSE-DOCS)).
- Contributions require a DCO sign-off; see [CONTRIBUTING.md](CONTRIBUTING.md).
