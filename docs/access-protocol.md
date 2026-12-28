# Third-party access and object delivery

This document specifies the security boundary implemented by
`crates/net-access`. It is separate from the owner `net-api` session API.

## Planes and keys

Owner administration remains the existing authenticated `net-api` surface.
Third-party applications use grants issued by a dedicated owner access key,
not by the network node identity and not by an owner session scope. Application
access keys, owner keys, and content encryption keys have distinct purposes.

A grant names capabilities and exact resource identifiers or owner-selected
resource classes. It cannot delegate by default. A session is derived from a
grant for one authenticated connection and is bound to a SHA-384 digest of the
handshake transcript and server nonce. Authorization checks that binding,
session expiry, grant expiry, and revocation for every request.

## Pairing and transport

Pairing produces a six-digit authenticating string from both public keys and
both random nonces. The owner compares the string on the trusted quantlinks
surface and in the application before pinning the server key and issuing the
grant. There is no trust on first use.

Control messages use a four-byte length prefix and a bounded JSON encoding.
The limit is one MiB and the message contains no bulk content. The handshake is
mutually authenticated: the server signs a challenge with the pinned owner
key, then the application proves its key over the complete transcript. A real
transport derives its channel binding from authenticated connection data; the
binding never travels in a request.

Local and remote carriers must expose the same protocol and authorization.
Remote listeners are not part of this crate and must be disabled by default,
require explicit owner configuration, reject zero-RTT for authorization, and
apply admission limits before parse or signature work.

## Resources and observations

A resource has an opaque identifier and a committed desired revision.
Changes specify the revision the caller saw and fields managed by a typed
operation. Unknown, unmanaged, and secret fields are rejected. Secrets use a
separate write-only operation and never appear in snapshots, change events,
errors, or audit.

Observation updates do not advance the desired revision. Watch history is
bounded; a client whose sequence has fallen out declines to guess and receives
a fresh filtered snapshot. Resource authorization filters snapshots and events
before they enter a client queue.

## Content termination

A `service-terminated` object names a service or node as recipient. Such a
node can decrypt it. The application downloads plaintext through the protected
data channel, but the server is inside the content trust boundary.

A `personal-endpoint` object names a personal identity mailbox. Senders verify
a signed device directory and wrap a fresh object content key with ML-KEM-1024
to each listed device key. A named signal signs the object body. Metadata,
chunk order, and content use AES-256-GCM with associated data binding the
recipient, record kind, and index. Every chunk and the metadata are verified
and the complete plaintext length is checked before content is returned.

A relay may verify storage, enforce quotas, and return ciphertext without
knowing a device decryption key. Removing a device from a later directory
version prevents new wraps to it. It does not revoke ciphertext or keys already
obtained by that device; recovery must be explicit.

## Data transfer

Control requests may produce a signed ticket for one object, mailbox, byte
range, direction, device key, and short lifetime. The ticket is not a bearer
credential. The data service verifies the signature and expiry, consumes the
single-use identifier, and requires proof of the named device key and a live
grant before reading bytes.

Bulk bytes travel on a separate data channel. A local carrier should pass a
connected socket pair through authenticated IPC rather than publish a
well-known transfer socket. A remote carrier uses an authenticated connection
with flow credit and bounded chunks. Object ranges are re-authorized after
resumption; the process receiving a file chooses its own temporary path,
verifies the final object, and adopts it atomically.

## Current integration status

The crate provides the tested authorization, resource, content, mailbox,
ticket, and framed protocol primitives, plus Unix control/data listeners with
an end-to-end encrypted ranged download test. Connecting resource operations
to the daemon's interface and radio reconcilers, persisting grants and objects,
providing owner approval UI, adding the remaining owner CLI and platform
handle-passing adapters, and adding remote QUIC carriers are integration work. Those pieces must not bypass the policy
and object checks here.
