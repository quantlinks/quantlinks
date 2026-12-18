# Service-manager assets

This directory contains install-time service assets for the privileged `netd`
daemon. All privilege is confined to service installation and the explicitly
granted capability set; `netd` never escalates privileges at runtime.

- `systemd/quantlinks-netd.service` — hardened systemd unit with only
  `CAP_NET_ADMIN`, `NoNewPrivileges=true`, `ProtectSystem=strict`, a syscall
  filter, and `Restart=on-failure`.
- `launchd/org.quantlinks.netd.plist` — macOS LaunchDaemon plist intended to be
  registered through `SMAppService` during installation.
- `windows/Install-NetdService.ps1` — Windows SCM installer that copies
  `netd.exe` and provisions the architecture-matched Wintun `wintun.dll` driver
  at install time, then creates the `quantlinks-netd` service with crash
  recovery. Both `netd.exe` and `wintun.dll` PE headers are checked for matching
  x64/x86 machine type before installation.
- `linux/build-release.sh` — reproducible Linux x86_64 staging/archive script
  with optional feature-gated compio `io_uring` build validation.
- `macos/build-universal.sh` — reproducible x86_64 + aarch64 universal binary
  build via `lipo` with rustls + aws-lc-rs and optional hardened-runtime
  signing.
- `windows/build-release.ps1` — MSVC release staging with NASM check,
  `net-vpn/wintun-embed`, Wintun architecture validation, and `netd --help`
  smoke test.
- `../scripts/release/` — notarization, reproducibility verification, provenance
  and checksum generation, package smoke tests, and fork-rename export.

Run `./scripts/lint.sh assets` (also part of `./scripts/lint.sh`) to validate
the unit directives, plist structure, installer invariants, and release policy
assets locally and in CI. See `docs/release-engineering.md` for the full
release, signing, supply-chain, and docs pipeline.
