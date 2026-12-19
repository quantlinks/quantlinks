# Continuous verification and commons acceptance

This document maps the architecture's eight-stage verification pipeline to the
concrete gates in this repository. No stage is manual-only: PR smoke jobs run in
`.github/workflows/ci.yml`; scheduled long jobs run in
`.github/workflows/continuous-verification.yml`; release guards and evidence
run in `.github/workflows/release.yml`.

## Eight-stage pipeline

| Stage | Gate / script | PR coverage | Scheduled / release coverage |
| --- | --- | --- | --- |
| 1. NIST KAT, sanitizers, Miri, FFI boundaries | `net-crypto` ACVP KAT tests; `scripts/verify/unsafe-boundaries.sh`; `scripts/verify/sanitizers.sh`; `scripts/verify/miri.sh` | `rust` and pre-commit run `unsafe-boundaries.sh` plus KATs/tests; `verification` job reruns unsafe boundaries, ASan over `net-transport-io`/`net-vpn`/`net-air-iface`, and Miri over pure boundary models | Scheduled sanitizer/Miri reruns and release evidence |
| 2. Bolero property tests and Kani | `scripts/verify/property-tests.sh`; `scripts/verify/kani.sh`; `property-tests/` Bolero workspace; `crates/*/kani/*.rs` harnesses | `verification` job runs Bolero property tests and `kani` job proves `net-transport-proto`, `net-auth`, and `net-blobs` harnesses | PR gate on every change |
| 3. Continuous fuzzing and packet-mutation harnesses | `scripts/verify/fuzz-smoke.sh`; `scripts/verify/fuzz-long.sh`; `fuzz/fuzz_targets/*`; `net-transport-proto/tests/attack_harness.rs` | `fuzz-smoke` builds all libFuzzer targets and runs deterministic corpus/attack harnesses; `mutate_quic_packets`/`mutate_udp_datagrams` mutate control and UDP-like datagrams | Scheduled long fuzz runs retain corpus artifacts under `fuzz/corpus` |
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
  real unsafe platform FFI crates (`net-transport-io`, `net-vpn`,
  `net-air-iface`) on Linux.
- Workspace `rust-version` must not exceed the toolchain bundled with pinned Kani
  (`KANI_RUST_VERSION` in `scripts/verify/kani.sh`);
  `scripts/verify/check-kani-compat.py` runs in lint policy/pre-commit and in
  `kani.sh`, and pre-commit runs the proofs when local Kani setup is present.
  Kani injects a synthetic macro override crate, so `kani.sh` allows
  `macro-use-extern-crate` for that run only.

## Conformance vectors

`docs/vectors/` publishes JSON vectors for gateway, relay, bootstrap,
propagation, and media roles under CC BY 4.0, plus `net-auth.md` for pq-ucan.
`net-verification` verifies all vectors against the reference implementation and
is exercised in CI and release guard. Third-party implementation instructions
and the vector format are in `docs/vectors/README.md`. Vectors never contain
private keys or platform-specific secrets.

## Threat model and open risks

`docs/threat-model.md` is synchronized with the architecture's residual-risk
list and identifies which risks are mitigated by these verification gates versus
tracked engineering limitations (hardware energy measurements, noq/libcrux/
Wasmtime maturity, media UX, locale quality, and regulatory configuration
accuracy).

## Completed phase checklists

Phase plans 00–26 are tracked as checklists in their pull requests per the
working rules; Phase 24–26 acceptance checklists are checked in their PR
descriptions.
The repository gates above cover each phase's verification expectations:
- Phase 00–17: KATs, fuzz smoke, simulation tests, policy/envelope budgets,
  role surfaces, and packaging/service asset validators.
- Phase 18–23: API/daemon/auth/IPC/UI/release tests, CSP/accessibility/locale
  gates, SBOM/provenance/signing tooling, reproducible packaging, and docs-site
  validation.
- Phase 24: all eight stages, Kani/Bolero/fuzz, virtual-time simulators,
  conformance vectors, commons acceptance, and threat-model synchronization.

- Phase 27: live loopback HTTP/3/TLS gateway and disk site/blob persistence,
  persistent CRDT sync rooms/checkpoints/receipts, portable reference codec and
  capture/playback/MOS tests, E0 DTN/custody/airtime/sneakernet crash-recovery
  tests, role workload matrix refusals, and plugin host resource authorization
  tests are covered by `phase27_*` suites and run in the workspace Rust gate.
  External Opus/AV1/VP9 codecs and RFC 6330 interoperability are explicitly not
  claimed (ADRs 0013 and 0014).

- Phase 28: desktop/Tauri and packaging asset validation, live Playwright E2E
  against loopback `netd --web`, macOS app/plist/entitlements/notarization
  container checks, Windows NSIS installer install/upgrade/uninstall smoke,
  Linux `.deb`/`.rpm`/tarball install smoke, zero-account role entrypoint smoke
  tests, reference update server -> updater flow, and daemon -> redacted OTLP
  collector flow are covered by CI jobs, `phase28_*` suites, and
  `./scripts/lint.sh assets`.
