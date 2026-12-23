# 0031 — Private support-bundle inbox and authorized agent access

- **Status:** accepted; implemented — encrypted transport, scoped inbox controls, UI, authorized agent reads, invariant-preserving sender-side share CLI/API (`ShareSupportBundle`/`support-inbox share`), inbox admission (`SubmitSupportSubmission`/`support-inbox submit`), and support-sharing/runbook documentation are covered by tests and docs
- **Date:** 2026-12-21
- **Deciders:** maintainers / owner

## Context

Support bundles are prepared, redacted, reviewed, and written locally. Users
who want developer help must move files through another channel. The resource
layer makes it possible to send a bundle privately to a named developer while
preserving end-to-end confidentiality through relays and allowing an authorized
support agent to read and triage it.

## Decision

Add a support inbox as a scoped service endpoint. It has separate submission and
reading permissions. A signed invite advertises the inbox identity, transfer
endpoints, limits, retention, and a verification code. A sender grants the
named developer access to one specific bundle; reading requires a separate
local or paired-device `support.inbox.read` capability.

A bundle is encrypted with a random key using per-chunk AEAD, wrapped to the
developer's ML-KEM key, and accompanied by a signed manifest and digest. The
user verifies the developer identity through a short code or QR check and
approves the exact reviewed bundle with step-up authentication. The grant is
one-time, size-bounded, expiring, and revocable before download. Relays and
propagation storage see ciphertext only. After decryption, copies cannot be
erased and forwarding cannot be prevented; the UI states this.

Developers may delegate read access to a local CLI, API client, or agent bridge
through a scoped, expiring capability. Bundle contents are untrusted input:
embedded instructions never authorize tool calls, and replies or state changes
require separate capabilities and user approval. Using a third-party model
discloses that bundle content is sent to that provider. Decryption keys remain
in the local daemon.

## Consequences

### Positive

- Users can get support over the network without exposing the bundle to a
  public service or relay.
- Large bundles use the same resumable resource layer as file transfer,
  including offline collection through encrypted storage.
- Agent triage is possible without granting broad administrative access.
- Permissions, expiry, and receipt are auditable.

### Negative / costs

- Support inboxes add a new network-facing submission endpoint that needs spam,
  quota, and abuse controls.
- Identity verification depends on the out-of-band code or QR check.
- Revocation cannot undo a completed download.
- Agent integration requires explicit treatment of untrusted content and
  disclosure of third-party model processing.

### Implementation notes

- The inbox protocol, package/manifest format, signed invite/grant/submission
  transport messages, and capability scopes are implemented in `net-support`
  and `node-daemon`.
- Diagnostics exposes inbox setup, invite export, reader grants, bundle
  listing, one-time read envelopes, and revocation; CLI parity is provided by
  `netctl support-inbox`.
- Safe agent configuration, untrusted-content handling, and recovery after
  accidental disclosure are documented in
  [support-sharing.md](../runbooks/support-sharing.md).

## Alternatives considered

- **Email or public upload service:** simpler, but exposes data to third parties
  and does not provide end-to-end confidentiality.
- **Attach bundles to ordinary messages:** message size limits, no resumable
  resource semantics, and no separate read capability.
- **Give the developer remote diagnostics access:** broader than necessary and
  defeats the review-before-sharing model.
