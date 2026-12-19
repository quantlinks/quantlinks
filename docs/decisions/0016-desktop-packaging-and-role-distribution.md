# 0016 — Desktop packaging, platform installers, role binaries, and reference service roles

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** maintainers

## Context

The distribution layer requires installable desktop and role distribution on Linux, macOS,
and Windows without hosted-only roles or vendor accounts. The repository has a
shared localized web frontend, a Tauri v2 shell in an isolated workspace, a
privileged daemon/CLI, and release/supply-chain tooling, but previously shipped
only source-built binaries/tarballs and had no runnable entrypoints for the
self-hostable roles listed in `docs/roles.md`.

## Decision

- Build the Tauri v2 desktop shell against the shipped frontend bundle in a
  locked standalone workspace and validate it on Linux/macOS/Windows CI; keep
  the renderer token-free through the narrow local API bridge and preserve the
  strict CSP/capability allowlist. Run live Playwright E2E against loopback
  `netd --web` in addition to isolated mock-server tests.
- Ship per-platform desktop distribution assets: a signed/notarizable macOS
  `.app` bundle with Info.plist, entitlements, LaunchDaemon plist, and an
  `SMAppService` registrar helper in a notarytool-accepted zip/dmg container;
  a Windows NSIS installer with architecture-checked Wintun, `p2p://` protocol
  registration, shortcuts, service installation, and uninstall; and Linux
  `.deb`/`.rpm`/tarball packages with systemd units, desktop entry, MIME
  handler, icons, licenses, and docs.
- Provide dedicated runnable entrypoints and service assets for every
  self-hostable role: transport, relay, gateway, bootstrap/DHT,
  propagation/custody, identity tooling, update server, and telemetry
  collector. Daemon-backed roles expose only their role profile surfaces.
- Ship a minimal local update server that serves signed manifests/artifacts
  from a directory and bounded client fetch helpers feeding the existing
  offline-signature/anti-rollback updater, plus a minimal opt-in OTLP/HTTP JSON
  collector gated by an explicit sentinel file and defensive redaction.
- Extend reproducibility, SBOM/SLSA artifact generation, and fork-rename
  coverage to desktop bundles, installers, role binaries, and reference
  service binaries. No private signing keys enter the repository or CI.

## Consequences

- Platform CI runners require native toolchains (Tauri webview deps, NSIS,
  dpkg/rpmbuild, Apple signing/notarization only when operator credentials are
  supplied); unsigned builds remain smoke-testable and notarization is gated on
  operator-held secrets.
- `quantlinks-update-server` serves local HTTP/static files; HTTPS deployment is
  the operator's reverse-proxy responsibility. `quantlinks-telemetry-collector`
  is an opt-in reference receiver, not a mandatory vendor endpoint.
- Additional binaries increase release artifact count but reuse the same
  workspace lockfile/lint policy and `docs/roles.md` role table.

## Alternatives considered

- **Hosted-only update/telemetry services:** rejected by the self-hostable
  commons invariant and zero-account requirement.
- **Tauri-only installers for all platforms:** rejected because macOS
  SMAppService/LaunchDaemon and Windows SCM/Wintun/service registration need
  explicit platform assets and clean install/uninstall testing.
- **Keep only tarballs:** rejected because notarytool rejects raw tar.gz and
  users need platform installers with protocol/service registration.
