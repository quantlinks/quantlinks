# 0027 — Allowlisted update fetch, support-bundle workflow, and full-stack diagnostics

- Status: accepted
- Date: 2026-12-19

## Context

The live update control plane accepted local signed manifests and artifact
paths, but operators still had to fetch from the reference update server by
hand. The support-bundle redaction pipeline existed only as a library, with a
placeholder UI checkbox instead of a real review/write flow. Daemon and role
diagnostics were split across status, logs, qlog, host, update, and workload
APIs, with no unified metrics snapshot or OS resource metrics; the desktop
shell showed only a connection icon and tooltip.

## Decision

- Add an optional allowlisted update-source base URL
  (`netd`/role `--update-source`). Update plan/apply messages, local IPC,
  `netctl`, and the web/Tauri bridge accept inline manifest JSON or
  `manifest_url`, and inline artifact bytes or `artifact_path` or
  `artifact_url`. The daemon validates base-prefix containment, traversal,
  bounds, and fetch limits through `net-update`'s bounded HTTP client before
  the existing signature/channel/counter/digest/health checks run.
- Wire `net-obs` support bundles into `PrepareSupportBundle` and
  `WriteSupportBundle`. Prepare stores a redacted draft and returns only the
  preview (artifact names, digest, redaction counts). Write requires a stored
  prepared draft, matching digest, reviewer, and admin authority, then writes
  under `<state-dir>/support-bundles/`.
- Add a shared `GetDiagnostics` RPC/metrics snapshot used by `netd` and all
  daemon-backed role entrypoints, with service metadata, subsystem health,
  daemon/runtime/update metrics, bounded logs, qlog retention, and OS
  CPU/memory/disk/network/process metrics from a pinned `sysinfo`-backed
  `net-obs` module.
- Add `/healthz` and `/metrics` JSON endpoints to the reference update server
  and telemetry collector, plus optional configured probe URLs on the Tauri
  shell and a `--diagnostics-smoke` headless path.
- Expand the shared Diagnostics surface into a metrics/diagnostics dashboard
  and update the tray tooltip from the diagnostics snapshot.
- Add `scripts/verify/system-integration.sh`, a Linux PR gate job, a scheduled
  Ubuntu/macOS/Windows matrix, workflow preflight checks, and failure artifact
  uploads to exercise the real binaries together in an isolated workspace.

## Consequences

- Operators can plan/apply signed updates directly from an allowlisted local
  update server, while still supporting offline/local manifests and bounded
  file paths.
- Support bundles remain review-before-write and redacted by default, now with
  a real CLI and Tauri/web workflow instead of a static checkbox.
- Diagnostics and OS metrics are consistent across daemon/role/service
  boundaries, with graceful omission when a platform metric is unavailable.
- The full-stack harness builds all runtime binaries from a clean workspace and
  verifies update/restart persistence, support bundles, collector redaction,
  metrics endpoints, role diagnostics, and live UI flows; it exposed and fixed
  a macOS Keychain stdin length truncation by falling back safely for large
  metadata records.
