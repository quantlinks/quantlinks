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
  `quantlinks-net-vpn/wintun-embed`, Wintun architecture validation, and `netd --help`
  smoke test.
- `../scripts/release/` — notarization, reproducibility verification, provenance
  and checksum generation, package smoke tests, and fork-rename export.

Run `./scripts/lint.sh assets` (also part of `./scripts/lint.sh`) to validate
the unit directives, plist structure, installer invariants, and release policy
assets locally and in CI. See `docs/release-engineering.md` for the full
release, signing, supply-chain, and docs pipeline.


## Role and desktop distribution assets

- `systemd/quantlinks-{transport,relay,gateway,bootstrap,propagation,update-server,telemetry-collector}.service` hardened role units; the telemetry collector is opt-in via `/etc/quantlinks/telemetry-enabled`.
- `identity/quantlinks-identity.sh` wrapper for the identity/recovery tool.
- `linux/quantlinks.desktop` and `linux/quantlinks-p2p.xml` register the app and `x-scheme-handler/p2p`; `linux/build-release.sh` produces deterministic tarball plus `.deb`/`.rpm` when tools exist.
- `macos/Info.plist`, `macos/quantlinks.entitlements`, `macos/SMAppServiceRegistrar.swift`, and `build-universal.sh` produce a universal signed app bundle and notarytool-accepted `.zip`/`.dmg` (never raw `.tar.gz`).
- `windows/quantlinks.nsi` with `build-release.ps1` produces a real NSIS installer including desktop, daemons, role binaries, `wintun.dll`, `p2p://` protocol registration, and SCM service installation.

## Native media process and platform gates

- `crates/quantlinks-media` is a separate locked Cargo workspace that builds the per-user `quantlinks-media` process. It uses bundled libopus through `opus2`, `rav1e`/`rav1d-safe` for AV1, `cpal` for audio devices, and `nokhwa` for cameras. The daemon starts it with the user session and talks to it over a user-scoped token-authenticated local socket.
- Linux builds need `cmake`, `pkg-config`, `libasound2-dev`, and `libv4l-dev`; the package depends on `libasound2`. macOS bundles camera/microphone usage strings and hardened-runtime entitlements in `Info.plist` and `quantlinks.entitlements`, and signs the media binary inside `Quantlinks.app/Contents/MacOS/`. Windows stages `quantlinks-media.exe` beside `netd.exe`.
- `scripts/release/windows-signing.py` handles optional Authenticode signing with the same fail-closed handling of partial secrets as macOS. `scripts/verify/release-guard.sh` rejects any capability marked open in `crates/node-daemon/platform-gates.json` unless recorded evidence is complete.
