# 0042 — Four-plane access boundary

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

Third-party applications need to observe a node, change a few resources, and
exchange files and streams. The `net-api` session that `netctl` uses was built
for the node's own operator. Sharing it would give each application the
operator's reach, put media on a control channel, and expose the node to
programs its owner does not fully trust. The three planes in
`docs/mesh-links-design.md` divide the node's internals and do not draw a line
around outside applications.

## Decision

Access is split across four planes with separate endpoints, messages, and
keys:

- **Owner administration** creates and withdraws authority. Only signatures by
  the owner access key count, and the node stores just the public key.
  Sensitive changes proposed by applications wait here for approval.
- **Application control** is a versioned, bounded request protocol on its own
  local socket, pipe, or QUIC ALPN. An application authenticates with its own
  key and acts under one grant.
- **Application data** opens a separate channel for each transfer or stream.
  A single-use ticket from the control plane names the exact operation, and
  authority is checked again while bytes move.
- **Mesh delivery** moves sealed objects, directory pointers, and encrypted
  relay frames between nodes inside mesh-link sessions. Applications hold no
  mesh credentials, and ingress is closed until the owner opens it.

Grants are not delegable. Attenuation narrows one derived session, and the
narrowed rules must lie inside those in force. Application control and data
keys never decrypt personal content.

The contract between planes is published as generated schema, prose, and
vectors, and an independent client checks it. Unknown versions are refused.
Unknown capabilities are left out of the signed agreement, and methods behind
an unagreed capability fail before doing anything.

## Consequences

### Positive

- A stolen `netctl` session or application key cannot grant access.
- Bulk traffic cannot crowd out control, and revocation reaches live channels.
- Implementations can be written without reading `net-access`.

### Negative / costs

- Features that cross planes, such as approvals and relay, need a message on
  each side.
- Every new message changes generated files that must be committed.
- An application that hands a narrowed session to a helper in the same process
  still holds the key to a full one.

### Follow-ups

- Publish the SDK as a versioned crate with the next release.

## Alternatives considered

- **Scoped `net-api` sessions:** one broad API surface where any handler that
  forgets a check exposes operator authority.
- **Delegable grant chains:** harder to revoke and to explain to an owner.
- **Bulk bytes inside control frames:** bounds object size and delays other
  requests.
