# Agent guide

## Daemons and apps do the work

The renderer (`crates/net-ui/web`) is an optional client for display and
configuration. Daemons (`crates/node-daemon`) and native apps do all actual
work.

**Tauri presents state and sends user intent; the daemon owns the behaviour.**
The Tauri shell may own window, menu, tray, dialog, notification, and deep-link
presentation, but it must not implement policy, scheduling, network access,
verification, retries, persistence, or other application behaviour. Every
non-presentation capability exposed through Tauri must come from a daemon or
native app API and remain reachable from `netctl`. A native menu item or Tauri
command only renders daemon state or forwards the user's intent to that API. If
a behaviour would disappear when Tauri is removed, it is in the wrong layer.

- Put state, validation, authorization, protocol and link formats,
  orchestration, retries, timers, and background work behind the daemon API.
- Every feature must keep working with the renderer closed and be reachable
  from `netctl`.
- Map one user action to one daemon command. Do not chain calls in the
  renderer to complete an operation.
- Do not keep authoritative data in browser storage or in opaque blobs that
  the daemon stores without understanding.
- The renderer owns layout, localization, formatting, navigation, drafts, and
  advisory input hints. The daemon still validates every input.
- Owner signing stays outside the daemon, in `accessctl`.

## Workflow

- Implement and test daemon behavior first, then add the UI.
- When a codegraph index (`.codegraph/`) exists, use it to inspect call paths
  and the impact of a change.
- Follow [CONTRIBUTING.md](CONTRIBUTING.md) for commits, tests, lint, and
  review.
