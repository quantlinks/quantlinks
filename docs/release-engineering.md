# Release engineering, reproducible builds, and supply chain

This document describes the quantlinks release pipeline: how installable
artifacts are built for Linux, macOS, and Windows, how they are signed offline
with CNSA 2.0 algorithms, how update manifests are produced for the updater,
and how supply-chain evidence and documentation are generated.

## Reproducible builds

The reproducible-build entry point is `scripts/release/verify-reproducible.sh`.
It builds the requested workspace packages twice in separate clean target
directories under `target/repro/`, with:

- `LC_ALL=C`, `TZ=UTC`, `CARGO_INCREMENTAL=0`, and a pinned `SOURCE_DATE_EPOCH`
  (default: the commit timestamp);
- `--locked --release` so dependency resolution cannot drift;
- `-C debuginfo=0` and `--remap-path-prefix=<repo>=/workspace` in `RUSTFLAGS`
  so local filesystem paths do not leak into artifacts;
- the frontend bundle built from `crates/net-ui/web/pnpm-lock.yaml` before
  packaging.

It then compares SHA-384 digests of every produced binary and the embedded UI
bundle (`app.js`, `app.css`, `index.html`, bundled fonts) and fails on any
difference. Run it locally with:

```sh
./scripts/release/verify-reproducible.sh
```

The same script accepts `REPRO_PACKAGES` (for example
`quantlinks-node-daemon quantlinks-netctl quantlinks-net-release`) and `SOURCE_DATE_EPOCH`. The release workflow
uses the same flags for its Linux, macOS, and Windows matrix builds.

## Packaging assets

### Linux

`packaging/systemd/quantlinks-netd.service` is the hardened systemd template:

- `User=quantlinks` / `Group=quantlinks`, never full root;
- only `CAP_NET_ADMIN` via `CapabilityBoundingSet` and
  `AmbientCapabilities`, plus `NoNewPrivileges=true` and `ProtectSystem=strict`;
- a system-call filter and restricted address families;
- `--headless --role headless-relay`, with state in `/var/lib/quantlinks`.

`packaging/linux/build-release.sh` builds the Linux artifacts and stages
`netd`, `netctl`, `quantlinks-access`, the frontend bundle, the systemd unit, license/notice files,
the SBOM, and checksums into `dist/linux/`. The default build uses tokio for
the control plane. The optional compio `io_uring` completion path is built with
`--with-compio` (enabling `quantlinks-net-transport-io/compio`), which is Linux-only and is
runtime-probed: kernels older than 5.6, seccomp denials, or failed
`io_uring_setup` probes fall back to synchronous workers. GSO/GRO and batched
`sendmmsg`/`recvmmsg` are likewise runtime-probed and fall back to per-packet
sends/receives when a kernel or socket rejects them.

### macOS universal binaries

`packaging/macos/build-universal.sh` builds both `x86_64-apple-darwin` and
`aarch64-apple-darwin` and combines `netd`/`netctl`/`quantlinks-access` with `lipo -create`. Both
targets are built with the default `rustls` + `aws-lc-rs` provider; the
`fast-apple-datapath` path is deliberately not a release feature (macOS uses
stable `sendmsg`/`recvmsg` only). The script also checks the binary
architectures with `lipo -info`.

macOS TUN creation uses the `com.apple.net.utun_control` kernel control
(`utunN` with its 4-byte family header). The daemon runs as a root LaunchDaemon
registered through `SMAppService` from the signed app bundle, using
`packaging/launchd/org.quantlinks.netd.plist`. The app and helper binaries are
signed with the hardened runtime (`codesign --options runtime --timestamp`) and
notarized with `xcrun notarytool submit --wait` using credentials supplied only
through the operator's keychain/environment (`scripts/release/notarize-macos.sh`);
no signing identities, passwords, or API keys are stored in the repository.

### Windows MSVC installer

`packaging/windows/build-release.ps1` verifies that NASM and the MSVC build
tools are available for `aws-lc-sys`, builds Windows MSVC artifacts with the
`quantlinks-net-vpn/wintun-embed` feature enabled, validates that `wintun.dll` matches the
architecture of `netd.exe`, and stages `netd.exe`, `netctl.exe`, `quantlinks-access.exe`,
`wintun.dll`, `Install-NetdService.ps1`, checksums, and evidence under
`dist\windows\`. The installer copies the architecture-matched Wintun driver
once at install time; the Windows SCM service never self-elevates at runtime.
The Windows UDP driver explicitly disables URO/USO
(`UDP_RECV_MAX_COALESCED_SIZE=0`, `UDP_SEND_MSG_SIZE=0`) and uses IOCP
completion with runtime fallback.

## CNSA 2.0 release signing and verification

Release manifests are signed with **both** ML-DSA-87 and a stateful LMS/HSS or
XMSS-SHA2_10_256 key as specified in `docs/update-signing.md`. Private signing
keys never enter this repository, CI, or `netd`. The offline/HSM signer owns
one-time key state through `net_release::FileKeyIndex` (or an HSM equivalent):

1. Generate a deterministic SBOM from the build graph:

   ```sh
   net-release sbom --output dist/sbom.cdx.json
   ```

2. Build the unsigned manifest for an artifact with the desired channel and
   monotonic counter:

   ```sh
   net-release manifest --artifact dist/linux/quantlinks-linux-x86_64.tar.gz \
     --sbom dist/sbom.cdx.json --release-id v0.1.0 --counter 1 \
     --channel stable --output dist/manifest.json
   ```

3. Produce canonical signing bytes for the offline signer/HSM:

   ```sh
   net-release signing-bytes --manifest dist/manifest.json --output dist/manifest.signing-bytes
   ```

   The offline signer/HSM signs those exact bytes with ML-DSA-87 and its
   stateful LMS/XMSS key. Before publishing a stateful signature, the offline
   signer must atomically advance and persist its one-time index (the bundled
   `FileKeyIndex` persists the incremented index before returning the index to
   the HSM backend, so a crash burns rather than reuses a leaf).

4. Assemble the signed envelope from raw HSM-produced signatures:

   ```sh
   net-release assemble-signed --manifest dist/manifest.json \
     --ml-dsa-signature dist/ml-dsa.sig --stateful-scheme xmss_sha256_h10 \
     --stateful-signature dist/xmss.sig --trust-root dist/trust-root.json \
     --output dist/signed-manifest.json
   ```

5. Publish the signed manifest alongside the artifact, SBOM, checksums, and
   provenance. Operators/node updates verify it with:

   ```sh
   net-release verify --signed dist/signed-manifest.json \
     --trust-root dist/trust-root.json --artifact dist/linux/quantlinks-linux-x86_64.tar.gz \
     --sbom dist/sbom.cdx.json --channel stable
   ```

`net-release verify` runs the `verify_signed_manifest` path (ML-DSA-87 plus the
stateful signature), checks the artifact SHA-384 digest, enforces the requested
channel, and verifies the attached CycloneDX SBOM digest. The `UpdateEngine`
stores its anti-rollback counter outside the replaceable
installation and rejects replay/rollback; the release test suite exercises the
full sign → verify → apply → anti-rollback path against manifests generated by
these tools from actual files on disk.

The `net-release trust-root` command builds a public trust-root JSON document
from lowercase-hex public key files (ML-DSA-87 plus optional LMS/XMSS). It
accepts public keys only; private keys are never passed to `net-release`.

## Release channels and publishing workflow

Channels are `stable`, `beta`, and `nightly`. Releases are cut from
`.github/workflows/cut-release.yml` (or the local
`scripts/release/cut-release.py` fallback) and built by
`.github/workflows/release.yml` on `v*` tag pushes and manual dispatch. See
`docs/release-process.md` for the complete maintainer workflow. The Release
workflow validates exact `vX.Y.Z` tags against the crate version, creates a
draft GitHub release with grouped release notes, builds artifacts, and attaches
all evidence to the draft for manual review and publication.

- **guard**: runs the dependency/licence/deny gate (`scripts/lint.sh deny`)
  and verifies that release locale/policy assets are complete; a missing
  launch-locale string, missing runbook/policy asset, or disallowed dependency
  (for example `ring`, classical-only TLS, or a banned crypto crate) fails the
  workflow before any artifact can publish.
- **build matrix**: builds Linux x86_64 (default tokio path; the optional
  Linux-only compio `io_uring` feature is compiled and tested in the workspace
  Rust gate), macOS universal, and Windows MSVC packages using the reproducible
  scripts above; installs cargo-auditable for the release binaries so dependency
  metadata is embedded in an ELF/Mach-O/PE auditable section; runs package smoke
  tests against the produced binaries (including a clean Ubuntu container on
  Linux) and validates the service assets.
- **supply-chain**: generates CycloneDX SBOMs, SHA-384 checksums, SLSA v1
  provenance for the emitted subjects, and cargo-deny/licence audit output;
  uploads unsigned manifest templates (per target artifact) ready for offline
  HSM signing.
- **publish**: tag-gated release job verifies the evidence, signs
  `SHA384SUMS` with keyless Sigstore/cosign under the release job's OIDC
  identity, and uploads the artifacts, checksums, `SHA384SUMS.sigstore.json`,
  SBOM, provenance, and unsigned manifest templates to the GitHub release for
  the selected channel. Production manifest signing remains offline/HSM gated:
  the operator completes the offline signing steps above and attaches the
  resulting signed manifest before rolling out through the updater. CI holds
  no release private keys.

## Supply-chain artifacts

Every release run emits:

- `sbom.cdx.json` — deterministic CycloneDX 1.5 SBOM generated from
  `cargo metadata --locked`, with component names, versions, and licenses;
- `SHA384SUMS` — SHA-384 digests of every published artifact and metadata file;
- `provenance.json` — SLSA v1 provenance with subjects/digests, builder
  identity, invocation, and source commit;
- `SHA384SUMS.sigstore.json` — keyless Sigstore/cosign bundle over
  `SHA384SUMS`, created by the draft-attach job and verified with
  `cosign verify-blob` using the release workflow identity and
  `https://token.actions.githubusercontent.com` issuer as documented in
  `docs/release-process.md`;
- `cargo-deny.txt` — advisories/bans/licenses/sources audit output;
- audit metadata embedded in compiled binaries via `cargo auditable build`
  (verified by checking for the `.dep-v0` section on ELF artifacts).

`scripts/release/generate-provenance.py` emits the provenance JSON and
`SHA384SUMS`; it is deterministic given the commit, channel, release id, and
artifact files.

## Dependency and vulnerability policy

All lockfiles are monitored, not just the root workspace: the CI `deny` job,
scheduled supply-chain review, and release guard run
`scripts/verify/check-osv.sh`, which invokes OSV-Scanner recursively across the
root `Cargo.lock`, `fuzz/Cargo.lock`, `property-tests/Cargo.lock`,
`crates/net-ui/src-tauri/Cargo.lock`, `crates/quantlinks-media/Cargo.lock`, and
`crates/net-ui/web/pnpm-lock.yaml`.
`cargo deny check advisories bans licenses sources` remains the workspace
license/ban/source gate, and the semgrep job installs from the hash-pinned
`.github/requirements/semgrep.txt` lockfile.

`osv-scanner.toml` is the reviewed exception register. Every ignored advisory
must name the upstream chain, explain why it is not actionable, and carry an
`effectiveUntil` date. When an exception expires, CI fails until the dependency
is updated or the exception is renewed with fresh justification. New
medium-or-higher severity vulnerabilities with an available fix should be
patched promptly and must not remain unpatched for more than 60 days. Dependabot
keeps lockfile coverage and advisory visibility without opening pull requests;
dependency refreshes are reviewed and landed through the supply-chain review.

Current exceptions:

| Advisory | Upstream chain | Why it remains |
| --- | --- | --- |
| `RUSTSEC-2023-0089` (atomic-polyfill), `RUSTSEC-2026-0574`..`0582` (heapless 0.7.17 unsound APIs) | `wasmtime 51` → `cranelift-codegen` → `postcard 1.2.0` → `heapless 0.7.17` | postcard's only newer release is a 2.0 release candidate; revisit when stable postcard adopts heapless 0.9.4 |
| `RUSTSEC-2026-0173` (proc-macro-error2) | `hax-lib 0.3.7` macro stack in the pinned crypto-provider dependencies | no replacement in the pinned libcrux/hax line; revisit with the next pinned crypto-provider update |
| `RUSTSEC-2026-0215` (smallstr) | `yrs 0.28.2` (latest release) | unmaintained advisory with no fixed upstream version |
| `RUSTSEC-2026-0370`..`0372` (zvariant, zbus_names, zvariant_derive) | Tauri desktop notification/single-instance plugins → `zbus 5.19.0` | latest plugin releases still use the zbus 5 line; revisit when they move to zbus 6 |
| `RUSTSEC-2024-0436` (paste) | `rav1e 0.8.1` and `nokhwa 0.10.11` in the isolated `quantlinks-media` workspace | both latest releases still depend on paste 1.0.x and the unmaintained crate has no fixed upstream release; revisit when the media dependencies update |

## Security and dependency gates

The `protect-main` repository ruleset requires pull requests and the
`ci-required` status check on `main`, blocks force-pushes and branch deletion,
and keeps a documented repository-admin bypass for declared emergencies. The
`release-cut`, `release`, and `crates.io` environments require maintainer
approval before jobs can consume their secrets.

- **Dependency and supply-chain gates:** `cargo-deny` enforces the advisory,
  license, ban, and source policy in `deny.toml`; OSV-Scanner checks every
  Cargo/pnpm lockfile. New medium-or-higher severity vulnerabilities with an
  available fix must be fixed promptly and must not remain unpatched for more
  than 60 days; critical vulnerabilities and known exploits are fixed as
  rapidly as possible. Existing exceptions in `osv-scanner.toml` must name the
  upstream chain, justify why they are not actionable, and carry an expiry.
  License or source-policy violations fail CI until the dependency is replaced
  or `deny.toml` is deliberately updated and reviewed.
- **Static analysis:** semgrep, ast-grep, and the strict compiler/clippy lint
  set run on every change. Findings block merge while present; exploitable
  medium-or-higher findings are fixed before release. False positives must be
  suppressed narrowly with a documented reason and stay reviewable.
- **Release gate:** the release guard re-runs the dependency, license, policy,
  documentation, and signing checks. A release is not published while a
  blocking finding is unresolved or a security exception is unexpired.

## Fork-and-rename

`scripts/release/fork-rename.sh` exports a clean copy of the repository to a
new directory and rewrites the product/bundle identifiers and unit/service
names in packaging, Tauri config, and release docs without touching protocol
identifiers or source-level crate names. This lets downstream forks produce
installable builds under their own name while preserving upstream protocol
compatibility and the AGPL-3.0-only/CC-BY-4.0 licence notices. Review the
rewritten diff before publishing a fork's first release.

## Documentation pipeline

`quantlinks-docs` (from `net-release`) builds the versioned, localized static
site:

```sh
cargo run -p quantlinks-net-release --bin quantlinks-docs -- references --root . --write
cargo run -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --write
cargo run -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --check
```

- API reference markdown is generated from `crates/net-api`'s proto3 IDL.
- Configuration reference and JSON Schema are generated from `net-config`'s
  `ConfigDocument::json_schema()`.
- Policy assets validate every reference constraint-class bundle and require
  `docs/policy.md` to document all of them.
- Launch locales (`en`, `fr`, `zh-CN`, `ar`, `es`) are built from
  `docs/i18n/*.json`; a missing locale, missing string, direction mismatch, or
  unmarked machine-generated translation fails the build. The UI keeps its
  layout-only pseudo-locale separately.
- The in-app docs pane (`crates/net-ui/web/docs/ui-guide.md`) is validated at
  UI build time for all pinned anchors and at docs build time for version
  parity, so an installed build cannot link against docs for a different
  version.
- Static output under `docs/site/` is committed and verified by
  `./scripts/lint.sh docs` / CI; it includes per-locale HTML with localized
  navigation, RTL support, and machine-translation notices, plus all generated
  references and operational runbooks.


## Desktop, installers, and role distribution

The release pipeline turns into installable artifacts and runnable reference
roles:

### Desktop app and live E2E

`scripts/release/build-desktop.sh` builds the Tauri v2 `quantlinks-desktop`
shell in its locked standalone workspace against the shipped frontend bundle.
CI runs a Linux/macOS/Windows desktop matrix (frontend build/typecheck, Tauri
config/capability validation, `cargo check`/`clippy`, and a Tauri build), and a
separate live Playwright lane launches `netd --web` on loopback, reads the
per-launch session token from the session file, and drives the shipped frontend
(`scripts/release/live-e2e.sh`, `crates/net-ui/web/tests/live-e2e.spec.ts`) with
strict CSP, token redaction, locales/RTL/CJK, accessibility basics, and live
workload/API calls. The mock server remains only for fast isolated tests.

### macOS app, signing, and notarization

`packaging/macos/build-universal.sh` builds universal `x86_64`/`arm64` binaries
for all daemons/roles, desktop app, update server, and collector; stages
`Quantlinks.app` with `Info.plist`, icon, hardened-runtime entitlements,
`Contents/Library/LaunchDaemons/org.quantlinks.netd.plist`, and the
`SMAppService` registrar helper; signs with `MACOS_SIGN_IDENTITY` when supplied;
and emits `quantlinks-macos-universal.zip` plus `.dmg` when `hdiutil` is
available. `scripts/release/notarize-macos.sh` accepts `.app`, `.zip`, `.dmg`,
or `.pkg` containers, rejects raw `.tar.gz`, submits with
`xcrun notarytool submit --wait`, staples, and validates with `xcrun stapler`.
The release workflow notarizes the `.dmg` (or zip fallback) and smoke-mounts the
disk image to verify the app bundle, LaunchDaemon plist, and checksums.

### Windows installer

`packaging/windows/build-release.ps1` builds the workspace binaries with
`quantlinks-net-vpn/wintun-embed`, the Tauri desktop binary, validates PE machine
architecture against the provisioned `wintun.dll`, stages all role binaries and
docs, and invokes `makensis` (`packaging/windows/quantlinks.nsi`) to produce
`quantlinks-windows-<target>-installer.exe`. `Install-NetdService.ps1` copies
`netd`, `netctl`, `quantlinks-access`, desktop, and Wintun at install time, creates shortcuts, and
installs the `quantlinks-netd` SCM service with recovery actions. The NSIS
installer registers the `p2p://` protocol handler. Release CI smoke-tests silent
install, reinstall/upgrade, service/registry/file presence, and silent
uninstall.

### Linux packages

`packaging/linux/build-release.sh` builds all binaries and the desktop shell
and stages `quantlinks-linux-<target>.tar.gz`, a Debian `.deb` (with
`/usr/bin`, systemd units, `/usr/share/applications/quantlinks.desktop`,
`x-scheme-handler/p2p` MIME XML, icons, licenses, docs, and maintainer
scripts), and an RPM when `rpmbuild` exists. `REQUIRE_NATIVE_PACKAGES=1` makes
missing native packaging tools fail closed. Release CI verifies install,
reinstall/upgrade, and uninstall in a clean Ubuntu container. `WITH_COMPIO=1`
still validates the optional Linux `io_uring` build path.

### Self-hostable role binaries, update server, and collector

Every role in `docs/roles.md` has a dedicated entrypoint (`quantlinks-transport`,
`-relay`, `-gateway`, `-bootstrap`, `-propagation`, `-identity`) plus hardened
systemd units; identity tooling is a one-shot helper. `quantlinks-update-server`
serves signed manifests/artifacts from a local directory over bounded HTTP/static
files, and `net-update` provides `fetch_http_url`/`fetch_release_files` for the
operator update path. `quantlinks-telemetry-collector` (or any compatible OTLP
endpoint) receives opt-in OTLP/HTTP JSON; daemon export uses
`HttpOtlpTransport` and the collector defensively redacts payloads. Tests in
`net-release` and `node-daemon` prove the server -> updater flow and the
daemon -> collector redacted OTLP flow; the collector unit is gated by
`/etc/quantlinks/telemetry-enabled` and telemetry remains disabled by default.

### Supply-chain and fork rename coverage

`scripts/release/generate-supply-chain.sh` generates manifest templates and
provenance for archives and installers (`.deb`, `.rpm`, `.dmg`, `.exe`, `.pkg`,
`.msi`). `scripts/release/verify-reproducible.sh` covers all daemon/role/server
binaries and the Tauri desktop binary (`REPRO_INCLUDE_DESKTOP=1` default).
`scripts/release/fork-rename.sh` rewrites and renames the new packaging,
service, role, and installer assets alongside existing product identifiers.

## Assurance, hardware evidence, and supply-chain review

### Pinned-upstream upgrade checklist

Pinned upstream and tool versions are recorded in `docs/supply-chain-pins.json`
and checked by `scripts/verify/check-upstream-pins.py` (and by the scheduled
supply-chain review). Before changing any pinned upstream or tool:

1. **noq / noq-proto (QUIC):** read the upstream release notes/advisories, keep
   the exact Cargo pin, rerun the dedicated fuzz decoder and real packet/UDP
   mutation targets (`decode_network_wire`, `mutate_quic_packets`,
   `mutate_udp_datagrams`), the transport property tests, Kani
   control-frame/version proofs, and live loopback QUIC/HTTP/3/resolver tests.
2. **wasmtime / wasmtime-wasi (plugin runtime):** read advisories and
   compatibility notes, keep the exact pin, rerun plugin WIT/manifest/resource
   fuzz smoke and quota soak tests, plugin lifecycle/negative fixtures, and
   confirm the plugin host remains deny-by-default with no ambient WASI access.
3. **libcrux-ml-kem / libcrux-ml-dsa (PQ provider):** read upstream notes,
   keep exact pins, rerun ACVP/KAT vectors, provider parity tests, ML-DSA-87
   timing harness, ceremony/fuzz targets, and update conformance vectors.
4. **wire/codec stack (`h3`, `prost`, `tonic`, media/reference codecs):** keep
   exact pins where required, rerun conformance v1/v2 vectors, malformed frame
   fuzz targets, media bundle tests, and cross-role service smoke tests; do not
   add unreviewed codec or token/key handling.
5. **Typst / Kani / CI tool versions:** update `docs/supply-chain-pins.json`,
   `docs/whitepaper/build.sh`, `scripts/verify/kani.sh`, and pinned workflow
   installs together; rebuild the whitepaper PDF, rerun `check-kani-compat.py`,
   and run the Kani proof suite plus `./scripts/lint.sh all`.
6. **Tauri desktop stack (`tauri`, `tauri-build`, `wry`, `tao`, GTK/GLib):**
   update the exact pins in `crates/net-ui/src-tauri/Cargo.toml` and regenerate
   its standalone `Cargo.lock`; keep `glib >= 0.20.0` (GHSA-wrw7-89jp-8q8g /
   RUSTSEC-2024-0429) enforced by `docs/supply-chain-pins.json` and
   `scripts/verify/check-lockfiles.py`; run Tauri clippy/builds plus the
   docs-site Playwright smoke. Dependabot must cover the nested Tauri, fuzz,
   property-test, and frontend lockfiles.

Any upgrade PR must regenerate the docs site and the CycloneDX SBOM/SLSA
provenance path, record residual upstream risks in `docs/threat-model.md`, and
never claim universal throughput, latency, or energy thresholds from a single
host run.

### Supply-chain review and cargo-vet equivalent

`scripts/verify/supply-chain-review.sh` runs:

- `scripts/verify/check-upstream-pins.py` against `Cargo.lock`, Kani, Typst,
  and this checklist;
- `scripts/verify/check-lockfiles.py` against every Cargo/pnpm lockfile,
  verifying Dependabot directory coverage, pinned Tauri versions, and desktop
  advisory floors;
- `scripts/verify/check-release-signing.py` for macOS signing credential
  fail-closed behavior and release evidence checksum/provenance/SBOM/manifest
  verification;
- `scripts/verify/cargo-policy.py` (banned crates/policies);
- `cargo deny check advisories bans licenses sources` and records the output;
- an optional unified diff when a baseline artifact is supplied via
  `SUPPLY_CHAIN_BASELINE` (not produced by the scheduled workflow).

The scheduled continuous-verification workflow uploads `target/supply-chain`
artifacts. `cargo-vet` is not enabled because the project
does not maintain an external audit set; the documented equivalent is the
pinned-upstream checklist above plus `cargo-deny` advisory/license/ban/source
checks, `cargo-policy.py`, reproducible builds, `cargo-auditable` metadata,
CycloneDX SBOMs, and SLSA provenance. Adopt `cargo-vet` when an audit set with
reviewed third-party certifications exists, and keep the same policy gates.

### Author-run hardware measurements

`scripts/verify/hardware-measurements.sh` records host/board/commit metadata
and can run the feature-gated serial/BLE attachment test, ML-DSA-87 timing
variance harness (`crates/net-crypto/examples/ml_dsa_timing.rs`), and
energy-per-delivered-byte model harness (`crates/net-release/examples/energy_harness.rs`)
when `QUANTLINKS_HARDWARE=1` and optional `QUANTLINKS_SERIAL_DEVICE` /
`QUANTLINKS_BLE_DEVICE` values are supplied. Reports are explicitly labeled
`author_run: true` and `threshold_enforced: false`; default CI runs the
metadata-only form and never enforces flaky wall-clock thresholds. See
`docs/measurements/README.md`.

## CI, host-command, and Pages delivery

- Pull-request CI starts with a `changes` job that runs
  `scripts/ci/affected.py`. Workspace package changes select the affected
  packages and their reverse-dependency closure from `cargo metadata`; path
  filters select documentation, UI, desktop, live-E2E, system-integration,
  fuzz, verification, Kani, sanitizer, privileged-network, whitepaper, and
  shell lanes. Root manifests, toolchains, lint scripts, and selector changes
  force the full suite, while workflow changes select the shell/verification
  and node-daemon-dependent lanes. Pushes to `main`, nightly runs,
  merge-queue validation, `workflow_dispatch`, and PRs labeled `ci:full` run
  every lane. The `ui` and `live-e2e` jobs remain conditional; policy scanners,
  SPDX/REUSE licensing, DCO, and dependency policy stay always-on. `ci-required` is the single
  required fan-out check; it accepts `skipped` only for conditional lanes and
  fails on any failed or cancelled job. The `protect-main` ruleset requires
  `ci-required` on pull requests to `main` and blocks direct deletion or
  force-pushes; repository administrators retain a documented bypass for
  emergencies.
- The local pre-commit hook uses the same selector for staged files via
  `./scripts/lint.sh changed`. Full changes run the same local gate suite as
  `./scripts/lint.sh all` (excluding the separate `ui` and `live-e2e` gates);
  affected changes run always-on scanners plus the selected local Rust, docs,
  UI, whitepaper, shell, policy, and Kani checks. CI-only desktop, live-E2E,
  system-integration, fuzz, sanitizer, and privileged-network lanes remain in
  pull-request CI. Full local validation remains `./scripts/lint.sh all`.
- The docs lane also runs the release-documentation, workflow, release-process,
  release-signing, and vector/pin asset preflights, so docs-only pull requests
  cannot skip the assertions that guard documentation and release inputs.
- `scripts/ci/test_affected.py` covers docs-only, leaf-crate dependency closure,
  manifest, workflow, UI, fuzz, and whitepaper selections. The selector tests
  run before lane selection in CI.
- `scripts/verify/check-workflows.py` preflights all workflows for existing local
  script references, pinned action SHAs, scheduled reproducible frontend build
  ordering, fuzz corpus/artifact retention, and GitHub Pages deployment config.
- The scheduled reproducible job installs Linux Tauri build dependencies
  (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`, `patchelf`) because `verify-reproducible.sh` also builds the
  embedded desktop shell by default; without them `glib-sys`/GTK pkg-config
  lookup fails. The job builds `crates/net-ui/web` (`pnpm install --frozen-lockfile && pnpm run build &&
  pnpm run typecheck`) before `verify-reproducible.sh`; the script fails fast
  with a clear message if `crates/net-ui/web/dist/index.html` is missing and
  prints captured logs when a build fails. Workflow preflight asserts the
  Linux Tauri dependency installation and frontend ordering.
- `fuzz-smoke.sh` additionally checks release-profile compilation of all fuzz
  binaries so fuzz-only dependency/lint differences fail PR CI.
- Windows host route programming runs through validated PowerShell
  `New-NetRoute`/`Remove-NetRoute` command plans; Linux/macOS/BSD plans are
  validated and unit-tested, and injection-like route strings fail before spawn.
- `scripts/verify/upstream-upgrade-plan.py` emits an executable upgrade plan for
  every pinned crate/tool into `target/supply-chain/upgrade-plan.md` during
  supply-chain review.
- GitHub Pages workflow `.github/workflows/pages.yml` validates the localized
  docs site and deploys `docs/site` with pinned actions to
  https://quantlinks.github.io/quantlinks/. The repository Pages source must be
  set to GitHub Actions.
