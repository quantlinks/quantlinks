# 0040 — Owner presence for sensitive operations

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

A standing grant lets an application act unattended. Some actions, such as
trusting a contact, retuning a radio, or admitting a new device or client,
deserve a decision by the owner at that moment. The first approval flow showed
only a digest and covered a fixed handful of fields.

## Decision

Sensitivity is declared per field in the resource schema, with a fixed floor
for contact trust and radio transmission settings. Undeclared fields are
rejected and undeclared sensitivity counts as sensitive.

A sensitive request becomes a typed pending operation. The review surface
shows its exact values and signs a single-use decision bound to the digest of
the whole operation. The node executes the operation itself on approval, after
checking authority and revision again. Enrollment and grant or invitation
proposals use the same flow when owner policy enables it. Grants and
invitations are still signed by the owner key, and the node accepts only
artifacts that match the proposal.

Key release sits behind a `PresenceProvider` interface so that hardware-backed
presence can replace the passphrase default. Commands that change node
exposure, including the remote listener, require an owner signature rather
than access to the local admin socket.

## Consequences

### Positive

- The owner sees what will change before signing.
- Holding the daemon session file or the admin socket is not enough to grant
  access, enroll devices under policy, or open the listener.

### Negative / costs

- Pending operations do not survive a daemon restart. Clients submit again.
- An approved change executes without the requester being online.
- The existing local control API still lets its session holder manage node
  configuration and contacts directly.
- Operators moving offline bundles between devices must finish within five
  minutes.

### Follow-ups

- Add presence providers for hardware keys.

## Alternatives considered

- **Let the client redeem an approval later:** adds a second step and an
  interval in which an approved change waits unread.
- **Persist the queue:** needs durable replay tracking for decisions whose
  lifetime is a few minutes.
