# 0041 — Remote access transport

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

Remote applications reach a node over QUIC. TLS alone proves only that the
node holds a certificate. Authority comes from application keys, and the work
of checking those keys is open to anyone who can reach the port.

## Decision

Each control, transfer, stream, or pairing exchange uses its own QUIC
connection with a dedicated ALPN. TLS pins one certificate and has no
resumption or early data. Mutual authentication happens above TLS, and every
proof signs the connection's exporter.

Admission runs in order: stateless address validation, connection and rate
limits per IPv4 address or IPv6 /64, bounded handshake size and lifetime, then
a budget on signature work. Part of the capacity is kept for control sessions.
Migration is disabled so a connection stays charged to the source that opened
it. The same protocol and authorization code serves local and remote carriers.

Exposure persists only as the owner-signed command that enabled it.

Local Windows data channels are single-use pipes restricted to the owner and
to the process holding the control pipe.

## Consequences

### Positive

- Local and remote clients see identical authorization and revocation.
- A stolen proof is useless on another connection.
- Stalled transfers cannot fill the capacity kept for control.

### Negative / costs

- Every transfer pays for a full handshake and several signatures.
- Clients behind one NAT share a single source allowance.
- A client whose address changes must reconnect.
- Several hostile sources together can still exhaust the global budgets for
  as long as they keep attacking.
- On Windows, a second process that learns a data pipe's name can spoil that
  one transfer, though it cannot read or inject data.

### Follow-ups

- Consider multiplexing several transfers on one authenticated connection.

## Alternatives considered

- **TLS client certificates:** duplicates the grant model and ties authority
  to the TLS stack.
- **Session resumption for speed:** adds state and an early-data surface to a
  path that carries authority.
