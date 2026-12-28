# quantlinks-net-access

Scoped third-party access and encrypted delivery primitives for quantlinks.
The crate is transport-independent: sockets, QUIC, and daemon composition live
outside it, while authorization and content rules live here.

## Modules

- `grant`, `pairing`, `session`: owner-signed grants to application keys,
  owner-compared pairing strings, connection-bound sessions, and immediate
  revocation.
- `resource`: stable resources, per-resource revisions, write-only secrets,
  typed field ownership, idempotent changes, and bounded watch projection.
- `content`: personal identity device directories, ML-DSA-signed objects,
  ML-KEM-1024 key wrapping, and AES-256-GCM encrypted manifests and chunks.
  The public mode states whether a service or a user's devices terminate
  protection. A relay without a recipient key cannot decrypt personal objects.
- `transfer`: encrypted object mailboxes and short-lived, signed, single-use
  transfer tickets bound to the receiving device key.
- `local` (Unix): user-only control and data listeners, separate data authentication over a one-time ticket, and ranged sealed-object download.
- `protocol`: bounded length-prefixed control framing, mutual challenge/proof
  authentication, and capability-checked requests. Bulk data is not carried by
  this protocol.

## Security properties

Grants are rooted in an owner key separate from the mesh identity. A copied
session identifier or transfer ticket does not authenticate a connection:
sessions are bound to an authenticated transcript digest, and a data connection must
prove the device key named by the ticket. Authorization is re-evaluated for
every request, so revocation stops subsequent operations immediately.

Resource snapshots and events never contain secret fields. Observation does not
advance desired revision; a stale change cannot overwrite a newer one. Object
receipt verifies the sender, identifier, metadata, chunk order, and complete
length before releasing plaintext. Removing a device from a directory affects
newly wrapped content only; it cannot erase previously delivered content.
