# 0038 — Access content termination and delivery

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

Application content moves between nodes that different people may operate.
Senders need to know who can read it, and receiving nodes need a say in what
they store. Earlier access code carried objects only over the radio resource
path and stored any well-formed object that arrived.

## Decision

Every object names one termination mode in its signed header.

- `personal-endpoint`: the content key is wrapped to enrolled user devices.
  Nodes in between verify the signature, chunk digests, and size and hold only
  ciphertext.
- `service-terminated`: the content key is wrapped to a key held by the
  destination node. That node opens the object and serves a signed delivery
  container to authorized clients.

Objects cross nodes over a typed envelope inside sealed mesh-link sessions on
UDP, with a windowed, paced sender. Radio keeps the resource path up to
256 KiB. The outbox retries with exponential backoff until the destination
sends a receipt, which follows the durable commit.

A node admits an object only when it hosts the mailbox: an enrolled service
key or a bound device directory that the object is wrapped to, or a mailbox
the owner listed. The owner's ingress policy also limits peers, senders, size,
and bytes per peer. Object send and transfer grants may be scoped to a
mailbox.

## Consequences

### Positive

- The trust boundary is explicit per object.
- A linked peer cannot fill a node's storage by default.

### Negative / costs

- Hosted and intermediary nodes still see the sender key, mailbox, size, and
  times.
- A personal object wrapped to devices added after the copy of the directory
  held by the receiving node is retried until that node has the directory.

### Follow-ups

- Report termination and path in client interfaces.

## Alternatives considered

- **Open store-and-forward for any mailbox:** rejected because any linked
  peer could consume storage.
- **Carrying bulk objects in resource frames over UDP:** 128-byte chunks and
  per-chunk acknowledgements do not suit media.
