# 0026 — Update control-plane web/Tauri parity and diagnostics UI

- Status: accepted
- Date: 2026-12-19

## Context

The daemon and `netctl` gained live signed-update plan/apply controls, but the
shared web/Tauri API bridge and renderer exposed no update workflow. Operators
using the desktop shell or loopback web admin could inspect diagnostics but
could not review an update plan or apply a signed release without dropping to
`netctl`.

## Decision

- Extend `WebApiBackend` and `dispatch_backend_call` with `plan_update` and
  `apply_update` methods. `NodeWebBackend` calls the daemon API with the
  server-held admin chain; the Tauri `ShellBackend` delegates through the thin
  `netctl` local client, preserving the no-token-in-renderer boundary.
- Add update plan/apply types and methods to the shared TypeScript API client,
  both HTTP and Tauri transports.
- Add a Diagnostics update card that accepts signed manifest JSON and a
  daemon-local artifact path, displays verified release/channel/action,
  stored/proposed counters, current release, and typed diff, gates apply behind
  an explicit confirmation checkbox, and renders activation or rollback results
  with previous release and cause.
- Localize the new controls across all launch locales plus the pseudo-locale,
  update the pinned in-app UI guide, and cover plan/apply/rollback and bridge
  dispatch in Rust web tests and Playwright UI tests plus live `netd --web`
  update integration tests.

## Consequences

- Web/Tauri operators can review and apply signed updates with the same
  signature, channel, anti-rollback, digest, slot, and rollback enforcement as
  the CLI, while the renderer still holds no release or counter-signing keys.
- Artifact input remains a bounded daemon-side path (64 MiB cap enforced by the
  daemon); the renderer never uploads package bytes or accesses the filesystem.
- The shared API bridge stays same-origin/token/Origin hardened and gains two
  additional admin-mutating methods whose execution is bound to daemon admin
  chains.
