# 0025 — Live signed-update control plane in the daemon and CLI

- Status: accepted
- Date: 2026-12-19

## Context

`net-update` already implemented signed manifest verification, anti-rollback
counters, A/B file slots, health probes, and rollback, but the privileged
daemon's local API and `netctl` had no plan/apply path for them. Operators had
to embed the updater in separate tooling, which bypassed the daemon's session
authority, state directory ownership, and single-writer boundary for slots and
counters.

## Decision

- Extend the versioned management API and shared local IPC schema with
  `PlanUpdate` and `ApplyUpdate` RPCs, messages, JSON transcoding, and tonic
  routes. Both require admin `session:config` authority; apply requires an
  idempotency key and one of inline artifact bytes or a bounded daemon-side
  regular artifact path.
- Add `UpdateControlConfig` to `DaemonConfig` and `netd` flags
  `--update-trust-root PATH` and `--update-channel stable|beta|nightly`. The
  daemon constructs `UpdateEngine` over `FileSlotManager`,
  `FileArtifactHealthProbe`, and `FileCounterStore` rooted under
  `<state-dir>/update/`.
- Persist a local counter-signing seed at `<state-dir>/update/state-key.bin`
  with user-private permissions when no test seed is supplied. Keep release
  signing keys offline/HSM and outside the daemon.
- Expose `netctl update plan --manifest PATH` and confirmation-gated
  `netctl update apply --manifest PATH --artifact PATH [--idempotency-key KEY]`
  with schema-derived JSON payloads and human rendering.
- Keep all signature, channel, rollback counter, delta base, artifact digest,
  health-gated activation, and automatic rollback checks on the existing
  `UpdateEngine` path; log plan/apply outcomes in daemon state logs.

## Consequences

- Operators can review and apply signed updates through the authenticated local
  API and CLI without a parallel update path, while read-only sessions are
  rejected and replay/tamper failures stay fail-closed.
- Slots, counters, and the local counter-signing seed survive daemon restarts
  when the state directory is persistent; backing up or deleting that directory
  directly affects anti-rollback continuity.
- Local artifact paths let large update packages bypass the bounded JSON IPC
  line limit while still enforcing a 64 MiB cap, regular-file checks, and
  manifest digest verification before slot writes. Inline artifact bytes remain
  available for small API/test payloads.
- Release signing ceremonies, trust-root generation, and the reference update
  server are unchanged; documentation and generated API/site references are
  updated alongside the API schema.
