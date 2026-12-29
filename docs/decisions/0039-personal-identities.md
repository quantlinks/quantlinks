# 0039 — Personal identities and device directories

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

Personal content should reach all of a person's devices, including offline
ones, through nodes that can hold only ciphertext. Mailbox names are local to
one node, so another person on another node can pick the same name.

## Decision

A person's identity is a root signing key stored as a `UserIdentity` key on an
owner device. Content keys of devices are ML-KEM keys in `ContentDevice`
custody. Neither lives on a headless node. The root signs an expiring, versioned
directory that names the devices and the hosting node and mailbox.

Enrollment starts with a public request from the joining device and ends when
the owner confirms its fingerprint. Enrolling a node is a separate, explicit
choice recorded in the directory.

Nodes advertise digest and version pointers in the existing signed service
catalog and exchange catalogs and bodies with linked peers over the delivery
channel. Senders address people by identity identifier and durably remember
the newest version seen.

Headless nodes are administered with bundles signed on the owner's device.

## Consequences

### Positive

- A node cannot substitute devices or claim another person's identity.
- The expiry bounds how long a withheld update can hide a removal.

### Negative / costs

- Linked peers learn which identities a node hosts and their device lists.
- Discovery reaches directly linked peers only, and at most ten identities
  per node.
- A peer that advertises a version it never serves prevents resolution of
  that identity while linked.
- Owners must renew directories before they expire.

### Follow-ups

- Put enrollment under owner approval when local policy requires it.

## Alternatives considered

- **Global mailbox names:** need a naming authority.
- **Store whole directories in the DHT:** post-quantum keys and signatures
  exceed its value limit.
