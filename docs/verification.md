# Continuous verification and commons acceptance

This document maps the architecture's eight-stage verification pipeline to the
concrete gates in this repository. No stage is manual-only: PR smoke jobs run in
`.github/workflows/ci.yml`; scheduled long jobs run in
`.github/workflows/continuous-verification.yml`; release guards and evidence
run in `.github/workflows/release.yml`. Run the matching local gates with
`./scripts/lint.sh rust`, `./scripts/lint.sh kani`, `./scripts/lint.sh policy`,
and the `scripts/verify/` scripts named in the pipeline table.

## Eight-stage pipeline

| Stage | Gate / script | PR coverage | Scheduled / release coverage |
| --- | --- | --- | --- |
| 1. NIST KAT, sanitizers, Miri, TSan, FFI boundaries | `net-crypto` ACVP KAT tests; `scripts/verify/unsafe-boundaries.sh`; `scripts/verify/sanitizers.sh`; `scripts/verify/thread-sanitizer.sh`; `scripts/verify/miri.sh`; `scripts/verify/linux-integration.sh` | `rust` and pre-commit run `unsafe-boundaries.sh` plus KATs/tests; `verification`/`memory-safety` jobs run ASan over `net-transport-io`/`net-vpn`, TSan over IPC/API/observability/supervisor, Miri over pure transport/auth/blobs/VPN/constrained models, and privileged Linux netns/TUN/resolver lane | Scheduled sanitizer/Miri/TSan and privileged integration reruns, hardware metadata job, and release evidence |
| 2. Bolero property tests and Kani | `scripts/verify/property-tests.sh`; `scripts/verify/kani.sh`; `property-tests/` Bolero workspace (policy/update/sync/constrained/DTN/air/auth/blobs/transport); `crates/*/kani/*.rs` harnesses | `verification` job runs Bolero property tests and `kani` job proves `net-transport-proto`, `net-auth`, `net-blobs`, and `net-constrained` harnesses | PR gate on every change |
| 3. Continuous fuzzing and packet-mutation harnesses | `scripts/verify/fuzz-smoke.sh`; `scripts/verify/fuzz-long.sh`; `scripts/verify/seed-fuzz-corpus.py`; `fuzz/fuzz_targets/*`; crate `tests/fuzz_smoke.rs` suites; `net-transport-proto/tests/attack_harness.rs` | `fuzz-smoke` builds all libFuzzer targets and runs deterministic corpus/attack harnesses across air framing, VPN/TUN headers, sync objects, update metadata, API frames, plugins/resources, resolver/overlay, and **real `noq-proto` QUIC/coalesced-UDP mutation** (`mutate_quic_packets`/`mutate_udp_datagrams`) | Scheduled long fuzz seeds deterministic corpus inputs and retains `fuzz/corpus` + `fuzz/artifacts` under continuous verification |
| 4. Deterministic qlog snapshots | `insta` snapshots in `net-obs` and `net-transport-proto` tests | Rust gate and `simulators` job assert qlog anomaly and Multipath migration snapshots | Snapshots stay committed in source and are rerun by the PR gates |
| 5. Dual-envelope network benchmarks | `scripts/verify/bench-netns.sh`; `scripts/netns-smoke.sh`; `net-transport-io` offload/sharding tests | `rust` runs transport-io/offload tests; `simulators` runs deterministic E0/E3 wire budgets and sharding tests | Scheduled netns benchmark runs direct and lossy 100 Mbps/200 ms profiles with iperf3, probes GSO/GRO, and publishes `target/benchmarks/summary.md` + `.json` artifacts |
| 6. Virtual-time airtime/E0 verification | `net-air` `check-airtime-gate`; `net-envelope` `check-wire-budgets`; `net-constrained` virtual-time 120-node DODAG simulator | Rust gate runs airtime/byte-budget gates and E0 simulation tests; any E0 per-message or E3 per-flow byte increase fails `check-wire-budgets` | PR gate on every change and all platforms; hardware energy hook is tracked, no wall-clock multi-hour transfer test exists |
| 7. Suite migration, DTN, media, locale, policy | `simulators.sh`; `net-verification` commons tests; Playwright UI `localization`/screenshots; `check-country-branches.py`; policy tests | Rust/UI gates run virtual-time DTN 14-day blackout/2.56 s RTT/1e-3 BER/clock-skew, v1+successor suite migration/deprecation, PTT/MOS hooks, pseudo/RTL/CJK screenshots, policy conformance, and country enum/branch lint | Release guard validates localized docs site, policy conformance, and country lint |
| 8. Commons and self-hosting acceptance | `scripts/verify/commons-acceptance.sh`; `quantlinks-verify conformance`; `scripts/release/fork-rename.sh`; DCO/licence gates | `rust`/`verification` runs conformance and commons fixtures; `dco`/`deny` enforce contribution and dependency policy | Scheduled clean-checkout offline commons script builds every role, runs zero-relay/direct two-peer/offline identity/telemetry-disabled tests, fork-renames and rebuilds, and verifies bad DCO/licence inputs fail |

## Non-flaky threshold and performance policy

- Deterministic byte-budget, MTU, duty-cycle, lease, bitfield, and qlog checks
  are hard failures in every PR. `net-envelope --bin check-wire-budgets` fails on
  any E0 per-message or E3 per-flow byte increase; `net-air` fails duty-cycle or
  airtime feasibility violations.
- Throughput is hardware- and scheduler-dependent. The Linux netns benchmark
  always fails on missing probe data, broken GSO/GRO/sharding tests, or
  wire-budget regressions, but its Mbps floor is opt-in via
  `BENCH_MIN_MBPS_DIRECT` / `BENCH_MIN_MBPS_LOSSY` for dedicated runners.
- Benchmark artifacts are labeled `author_run: true` and include host/machine
  metadata. CI-host measurements are not universal SLAs; 10 Gbps claims require
  dedicated hardware runs with the threshold environment variables set.
- All virtual-time simulators use deterministic RNG seeds and virtual clocks;
  multi-hour E0 transfers are prohibited from wall-clock tests.
- Bolero property tests live in the isolated `property-tests/` workspace because
  Bolero's transitive `indexmap` pin conflicts with the newer `indexmap` required
  by Wasmtime in the main workspace lockfile. CI runs them as a first-class gate
  rather than dropping them from the main workspace dependency graph.
- Miri exercises pure sans-io boundary models; AddressSanitizer instruments the
  real unsafe platform FFI crates (`net-transport-io`, `net-vpn`) on Linux.
  `net-air-iface` keeps `#![forbid(unsafe_code)]`.
- Workspace `rust-version` must not exceed the toolchain bundled with pinned Kani
  (`KANI_RUST_VERSION` in `scripts/verify/kani.sh`);
  `scripts/verify/check-kani-compat.py` runs in lint policy/pre-commit and in
  `kani.sh`, and pre-commit runs the proofs when local Kani setup is present.
  Kani injects a synthetic macro override crate, so `kani.sh` allows
  `macro-use-extern-crate` for that run only.

## Conformance vectors

`docs/vectors/` publishes CC BY 4.0 JSON vectors for gateway, relay, bootstrap,
propagation, and media roles (`quantlinks-conformance-v1`) plus a v2
`services-v2.json` file and `schema-v2.json` covering HTTP/3 gateway
request/headers/errors, QUIC control-auth/anti-amplification/0-RTT
rejection/replay, E0 SCHC/ceremony, DTN bundle/custody/replay, media bundles,
update manifest/delta/counter anti-rollback, and plugin WIT/resource
boundaries (`quantlinks-conformance-v2`), and `access-v2.json` for the
[access protocol](access-protocol.md). Negative, tamper, and replay vectors
are included. `net-verification` verifies all vectors against the reference
implementation in CI and release guards; `docs/vectors/README.md` documents
third-party instructions and schema metadata. Vectors never contain private
keys or platform-specific secrets.

## Threat model and open risks

`docs/threat-model.md` is synchronized with the architecture's residual-risk
list and identifies which risks are mitigated by these verification gates versus
tracked engineering limitations (hardware energy measurements, noq/libcrux/
Wasmtime maturity, media UX, locale quality, and regulatory configuration
accuracy).

## Verification coverage

The repository gates cover the shipped surfaces end to end:

- **Core protocol and cryptography:** KATs, fuzz smoke, simulation tests,
  policy/envelope budgets, role surfaces, radio airtime gating and shutdown
  coordination, mesh handshake retransmission/timeouts and role-scoped flood
  filtering, rotating unlinkable telemetry credentials and export-queue purge,
  sender-side support share package helpers, and packaging/service asset
  validators.
- **Management, UI, and release:** API/daemon/auth/IPC/UI/release tests,
  CSP/accessibility/locale gates, SBOM/provenance/signing tooling, reproducible
  packaging, and docs-site validation.
- **Feature acceptance coverage gate:** `scripts/verify/check-feature-coverage.py`
  derives the shipped surface from source metadata and requires
  `scripts/verify/feature-coverage.json` to cover every `net-api` action RPC,
  UI route, `netctl` command, config section, node role, and workload/service
  lane, with positive and negative evidence anchored in test files or
  verification scripts. Evidence
  must be a test path, verification script, or inline `#[cfg(test)]` module and
  must contain the recorded test/assertion anchor, so stale or source-only
  evidence fails. The gate also checks that the frontend API method table, the
  real web dispatch table, and the Playwright mock server cannot drift apart.
  New or removed surfaces fail `./scripts/lint.sh policy` until the matrix is
  updated, and the machine-readable report is written to
  `target/feature-coverage-report.json` and uploaded from CI; every shipped
  surface has positive and negative evidence, including live sender-side support
  share/submission and agent-read paths. The verification lane is selected whenever action, command, schema,
  role, or UI-surface metadata changes.
- **Verification pipeline:** all eight stages, Kani/Bolero/fuzz, virtual-time
  simulators, conformance vectors, commons acceptance, and threat-model
  synchronization.
- **Live workloads:** live loopback HTTP/3/TLS gateway and disk site/blob
  persistence, persistent CRDT sync rooms/checkpoints/receipts, portable
  reference codec and capture/playback/MOS tests, E0 DTN/custody/airtime/
  sneakernet crash-recovery tests, role workload matrix refusals, and plugin
  host resource authorization tests are covered by workspace integration test
  suites and run in the workspace Rust gate. External Opus/AV1/VP9 codecs and
  RFC 6330 interoperability are explicitly not claimed (ADRs 0013 and 0014).
- **Desktop and packaging:** desktop/Tauri and packaging asset validation, live
  Playwright E2E against loopback `netd --web` (launch token redaction,
  every shipped UI route, workloads, locales/RTL, network plan/apply and
  emergency stop, messages, telemetry consent, support inbox, support bundle,
  leak test/doctor, and per-method API authorization refusals), docs-site
  Playwright smoke
  (search resolution across root and nested pages, theme persistence, code-copy,
  mobile navigation, RTL/locale layout), macOS app/plist/entitlements/
  notarization container checks, Windows NSIS installer
  install/upgrade/uninstall smoke, Linux `.deb`/`.rpm`/tarball install smoke,
  zero-account role entrypoint smoke tests, reference update server -> updater
  flow, and daemon -> redacted OTLP collector flow are covered by CI jobs,
  integration suites, and `./scripts/lint.sh assets`.
- **License metadata:** `reuse lint` runs as the always-on `license` gate,
  checking SPDX headers on hand-written source files and the path-based
  licensing annotations in `REUSE.toml` for generated output, documentation,
  configuration, and third-party assets.
- **Dependency lockfiles:** `scripts/verify/check-lockfiles.py` runs in
  `./scripts/lint.sh deny` and supply-chain review, verifying Dependabot covers
  every Cargo/pnpm lockfile, Tauri exact pins match the standalone lockfile, and
  desktop advisory floors (GLib >= 0.20.0) hold.
- **Release process:** `scripts/verify/check-release-process.py` validates
  version bumping, grouped release notes, the Cut release workflow boundary,
  and draft-release safeguards. `scripts/verify/check-release-signing.py` covers
  macOS credential fail-closed validation and release evidence checksum/
  provenance/SBOM/manifest verification. Workflow preflight and the release
  guard run the same checks.

## Adversarial coverage, hardware evidence, and security review

- **Fuzzing every untrusted boundary:** targets cover VPN/TUN headers,
  CRDT sync logs/deltas/snapshots/checkpoints, update manifest/counter/delta/
  SBOM JSON, management API protobuf/JSON frames, air-interface framing
  (RNode/KISS/HDLC/AX.25/BLE/serial/Pipe), plugin WIT/resource boundaries, and
  real `noq-proto` packet/coalesced-UDP mutation. `seed-fuzz-corpus.py` seeds
  deterministic boundary inputs before scheduled long runs; artifacts/corpus
  retention is wired in continuous verification.
- **Property and formal expansion:** Bolero tests cover restrict-only policy
  merge, update manifests/counters/SBOM, sync binary codecs and bounded
  decode behavior, E0 parcel/SCHC headers, DTN replay windows, air
  fragmentation/reassembly, config policy monotonicity, and lease containment;
  Kani proofs cover E0 parcel/SCHC headers and lease containment, plus existing
  transport/auth/blobs harnesses; air fragmentation and DTN replay state machines
  are covered by expanded Bolero properties and soak tests.
- **Sanitizers/Miri/integration:** ASan/LSan remain on unsafe platform crates;
  TSan covers IPC/API/observability/supervisor worker pools; Miri covers new
  pure VPN/constrained boundary models; the privileged Linux lane runs netns
  loss/latency, live loopback QUIC/TLS, resolver/DoQ, and TUN checks when the
  runner exposes `/dev/net/tun`.
- **External radio support:** deterministic PTY and fake-modem tests cover
  RNode detect/configuration handshakes, KISS framing, radio policy refusals,
  TX/RX custody flow, and reconnect/error counters in CI. Real board
  validation is recorded in `docs/measurements/` and remains author-run.
- **Hardware measurement honesty:** serial/BLE hardware-loop tests are
  feature-gated and environment-gated; ML-DSA-87 timing and energy-per-byte
  harnesses write author-run metadata with `threshold_enforced: false` and no
  default CI wall-clock threshold. See `docs/measurements/README.md`.
- **Security/supply-chain closure:** live attack surfaces are audited in
  `docs/threat-model.md`; `scripts/verify/supply-chain-review.sh`
  records advisory/license/ban/source checks, the recursive OSV scan across
  every Cargo and pnpm lockfile (`scripts/verify/check-osv.sh` with the
  expiring exception register in `osv-scanner.toml`), and pinned upstream
  diffs; `docs/supply-chain-pins.json` and the upgrade checklist cover noq,
  wasmtime, libcrux, Typst, and Kani, with a documented cargo-vet equivalent.
  CI also runs an OpenSSF Scorecard workflow and a hash-pinned semgrep install.
- **Soak, abuse, and chaos coverage:** bounded tests cover daemon journal
  restart/recovery, A/B file-slot upgrade/rollback/restart, handle rotation/
  recovery, replay windows, and plugin resource quota abuse. The isolated
  system harness also rejects corrupt configuration files, refuses duplicate
  daemons on a locked state directory, crashes (`SIGKILL`) and restarts the
  desktop and peer daemons, verifies persisted config/update/message state,
  and checks that the launch bearer token never appears in logs or support
  bundles.

## Code coverage visibility

`./scripts/verify/coverage.sh` runs the workspace tests under
`cargo-llvm-cov` and writes `target/coverage/lcov.info`, an HTML report, and a
text/JSON summary. The scheduled `coverage` job in
`.github/workflows/continuous-verification.yml` uploads those reports for
trend visibility; it fails when tests or instrumentation fail, not on a fixed
coverage percentage. Coverage is collected on Linux, so platform-gated code
paths may appear uncovered there; use the reports to find untested security
boundaries rather than as a release gate. Any future ratchet or per-crate
floor should be chosen after reviewing a baseline and documented here.

Run the full workspace report or a focused package check locally:

```sh
./scripts/lint.sh coverage
./scripts/lint.sh coverage -p quantlinks-net-policy
```

## Local test cleanup

Contributor test and integration runs leave ignored artifacts under the
repository (for example Playwright reports, `target/system-integration*`, and
auxiliary integration build directories). Preview and remove them with the
contributor cleanup helper:

```sh
./scripts/dev.sh clean --dry-run   # list what would be deleted
./scripts/dev.sh clean             # remove test/runtime/generated junk
./scripts/dev.sh clean --all       # also remove Cargo targets, fuzz/property
                                   # targets, node_modules, and Tauri outputs
```

The default cleanup never removes tracked files or the main Cargo build cache;
`--all` is the full reset for a clean rebuild. In CI, run the cleanup only
after failure artifacts have been uploaded.

## Workflow preflight, host-command hardening, and docs delivery

- **PR CI split and test parallelism:** PR CI separates a Ubuntu `rust lint,
  docs, platform` lane from per-OS `rust tests` lanes that run `cargo-nextest`
  with `.config/nextest.toml` profiles, and builds the frontend bundle once as
  an artifact shared by UI/desktop/live-E2E/system-integration jobs. Local
  `scripts/lint.sh rust-lint` and `rust-tests` mirror the split.
- **Scheduled CI reliability:** `scripts/verify/check-workflows.py` validates
  local script references, pinned action SHAs, fuzz corpus/artifact retention,
  Pages workflow deployment settings, and that the reproducible-build job
  installs Node/pnpm, uses `pnpm install --frozen-lockfile`, and builds,
  lints, and typechecks `crates/net-ui/web` before running
  `verify-reproducible.sh`. It rejects `npm`/`npx` commands and requires
  `pnpm/action-setup`, pnpm cache configuration, and the pnpm lockfile.
  `scripts/lint.sh assets` validates the pinned `packageManager`, strict pnpm
  workspace settings, strict TypeScript flags, and the type-aware Oxlint
  configuration. The node-daemon workflow-preflight integration test
  runs the preflight in the Rust gate. `fuzz-smoke.sh` checks release-profile
  fuzz-bin compilation, and `verify-reproducible.sh` fails fast with an
  actionable message when the embedded frontend bundle is absent and prints
  captured build logs on failure.
- **Host command safety:** route prefixes are parsed as strict IPv4/IPv6 CIDRs;
  Linux `ip`, macOS/BSD `route`, and Windows PowerShell
  `New-NetRoute`/`Remove-NetRoute` plans are generated from validated input and
  tested for all target dialects. Invalid/whitespace/control/injection input
  fails before any CommandRunner invocation.
- **Keystore subprocess hygiene:** tests assert invalid service/key identifiers
  fail before spawning and platform keystore source never passes secret material
  through process arguments.
- **Upstream maintenance:** `scripts/verify/upstream-upgrade-plan.py` maps every
  pinned crate/tool in `docs/supply-chain-pins.json` to executable verification
  lanes, emitted by the scheduled supply-chain review.
- **Docs and Pages:** quick start, install, user, operator, CLI, configuration,
  and troubleshooting pages are generated/localized in docsgen and deployed to
  https://quantlinks.github.io/quantlinks/ by `.github/workflows/pages.yml`
  using pinned-SHA Pages actions. The docs site includes link search, theme
  switching, responsive navigation, code copy controls, and section tables of
  contents. Generated pages declare a restrictive `Content-Security-Policy`
  meta tag (`default-src 'self'`, no inline scripts or styles) and a
  `no-referrer` policy. GitHub Pages cannot emit custom HTTP response headers,
  so `X-Content-Type-Options` and `X-Frame-Options`/`frame-ancestors` require a
  fronting CDN/proxy or a different host.

## Documentation link integrity and locale review ledger

- Docsgen rewrites local `.md` cross-links into generated `.html` pages for
  each locale/runbook path, and `pages.yml` continues to deploy validated
  `docs/site` including `.nojekyll`.
- `scripts/verify/check-docs-links.py` validates repository Markdown links
  resolve to real files and every generated site `href`/`src` stays within
  `docs/site`, resolves to an existing file, and never links raw Markdown
  sources; it runs in `./scripts/lint.sh docs`/pre-commit/CI/Pages.
- `docs/i18n/review-status.json` records explicit locale review status; docsgen
  rejects missing/unknown locales, mismatched statuses, or pending translations
  claiming a reviewer. The docs-integrity integration test executes the
  docs-link checker and validates the ledger.

## Bounded retention and quota soak coverage

- `net-obs` qlog burst soak verifies byte-budget rotation, anomaly retention,
  oversized-record dropping, and redaction of secret fields in snapshots.
- `net-resolver` cache soak verifies bounded replacement, expiry, E0-air
  population rejection, and TTL overflow rejection.
- `net-blobs` quota/GC soak verifies repeated eviction/removal cycles keep total
  accounting within configured limits. All suites run deterministically in the
  workspace Rust gate/pre-commit.

## Isolated full-suite system integration

`scripts/verify/system-integration.sh` builds all runtime binaries from a clean
target directory and runs them together with isolated temporary state:
`netd` (desktop, headless-relay, and field-relay roles), `netctl` CLI command
matrix including negative confirmation/idempotency/stale-generation refusals,
role daemons and smoke entrypoints, `quantlinks-update-server`,
`quantlinks-telemetry-collector`, `quantlinks-telemetry-ingest` authenticated
HTTP admin/refusal paths, allowlisted signed update fetch, config
plan/apply/explain plus policy/crypto/resilience views, leak test, telemetry
consent grant/revoke, support-inbox invite/authorize/list/revoke and agent
read refusal, cross-envelope message send/list/transmit/ingest, workload and
diagnostics views, support-bundle prepare/review/write, metrics/diagnostics
snapshots, two-process live UDP messaging with peer crash/restart persistence,
desktop crash recovery with replay rejection, corrupt-config and state-lock
refusals, secret-redaction checks in logs/support bundles, and optional Tauri
shell `--diagnostics-smoke` probing. When `SYSTEM_SKIP_UI` is not set and UI
prerequisites are built, it also runs the full live `netd --web` Playwright
suite.

`.github/workflows/ci.yml` runs the isolated harness on every Linux PR/push
with frontend/Playwright prerequisites and uploaded failure artifacts; the
system-integration job runs the UI-enabled harness, while the separate
`live-e2e` job runs Playwright against a real `netd --web` process when the
change selection does not already cover it through system-integration. The
desktop job builds the Tauri shell and runs the isolated harness
with `QUANTLINKS_DESKTOP_BIN` so `--diagnostics-smoke` executes in CI.
`.github/workflows/continuous-verification.yml` runs the service/CLI harness
in a scheduled Ubuntu/macOS/Windows matrix with UI skipped (no browser
prerequisites on Windows/macOS runners). `scripts/verify/check-workflows.py`
fails if the PR job, scheduled OS matrix, artifact upload, live E2E job, or
desktop diagnostics smoke wiring is removed or if the PR harness silently
skips UI again.
