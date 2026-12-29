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
The remote listener is disabled by default, requires explicit owner
configuration, rejects zero-RTT for authorization, and applies admission limits
before parsing or signature work (see Transport admission and binding).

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

## Cross-node delivery

A queued object names the 32-character mesh endpoint of its destination.
Between UDP peers it travels inside the sealed mesh-link session.

Each payload is `QLA2`, a kind byte, and fixed big-endian fields:

| Kind | Name | Fields |
| --- | --- | --- |
| 1, 2 | Ping, Pong | u64 stamp |
| 3 | Offer | 48-byte object id, u32 total |
| 4 | Accept | 16-byte transfer id |
| 5 | Data | id, u8 class, u32 total, u32 index, segment |
| 6 | Ack | id, u32 next, 16-byte bitmap |
| 7 | Receipt | 48-byte object id |
| 8 | Done | id |
| 9 | Refuse | id, u8 reason |
| 10 | Unknown | id |
| 11 | Stream | opaque bytes, used by application relay |

Segments hold 1180 bytes; only the last may be shorter. Classes are object
(1), directory (2), and control (3). An object transfer id is the first 16
bytes of the object id, and data is accepted only after an offer. Bit `i` of
an ack bitmap, least significant bit first, marks segment `next + 1 + i`.
Refusals count from zero: denied, quota, busy, invalid, unavailable. Vectors
are in `docs/vectors/access-v2.json`.

The receiver sends a receipt after the object is durably stored. The sender
accepts it only from the destination and otherwise retries with backoff until
the object expires. Clients that negotiated `delivery` can ask for progress.

Radio carries at most 256 KiB per encoded object through the resource path.

Ingress is closed by default. An object is admitted when its mailbox is an
enrolled service or a bound device directory and it is wrapped to one of
those keys, or when the owner listed the mailbox. `quantlinks-access
ingress-set <policy.json>` sets `mailboxes`, `peers`, `senders`,
`peer_quota_bytes`, and `max_object_bytes`. `delivery` and `settings` show the
current state. Owner commands are signed over their exact bytes, bound to one
node's service key, expire, and carry an increasing sequence.

`object-send` and `object-transfer` accept `mailbox` selectors as well as
`object` selectors.

## Revocation epochs

Each owner-signed revocation record lists every grant revoked so far. The
daemon refuses a record that omits an earlier revocation, and refuses
different content at an epoch it already holds.

Clients that negotiate `revocation-epoch` receive an epoch notice signed by
the service key. Its `body` is the exact signed JSON, prefixed for signing
with `quantlinks.integration.epoch-notice.v2` and a zero byte, and names the
owner, the grant, the epoch, the digest of the accompanying owner record,
whether the grant is revoked, and the channel binding. Notices travel in
`welcome.epoch`, in `Response::EpochNotice` after revocation, and on data
channels whose proof sets `epochs`. A revoked client that proves possession
of its key gets a notice in place of a session, with an empty `session_id`.
`WatchEpoch` waits up to 20 seconds for a change.

On a guarded data channel the binding is the SHA-384 digest of the proof
message, which ends in a zero byte and `epochs`. A `DataReply::Epoch` precedes
`Ready`. Each download segment starts with a zero byte, or a one byte followed
by the final notice. Uploads end with `DataReply::Epoch` and streams with
`StreamFrame::Epoch`. The daemon cancels live data channels as soon as a
revocation is committed. A channel that was busy may close without its final
notice, so the SDK asks once more on the control session after losing one.

Every SDK constructor takes an `AccessClientState` directory, which pairing
initializes. The tracker is re-read under a file lock and written atomically.
A lower epoch, a conflicting record, a bad signature, or a missing or damaged
tracker ends every channel of that grant. A background session follows new
epochs while the client is connected, and `ReconnectingClient` retries only
carrier loss and session expiry.

## Personal identities and directories

A personal identity is an ML-DSA-87 root key kept in a passphrase keystore on
one of the owner's devices. Each device keeps its own ML-KEM-1024 content key.
An identity identifier is the lowercase hex SHA-384 digest of the root public
key.

A directory body holds `identity`, `version`, `expires_at`, `host` (an
`endpoint` and `mailbox`, or null), up to 32 `devices`, and `node_devices`.
Keys and the signature are unpadded base64url. The signed bytes are
`quantlinks.integration.directory.v2`, a zero byte, and the compact JSON body
in that field order. The directory digest is the SHA-384 of those bytes. An
expired directory is not used to encrypt, and one expiring more than 366 days
ahead is refused.

A joining device produces a public request. The owner compares its
fingerprint, the first 16 bytes of the SHA-384 digest over
`quantlinks.integration.device-request.v2`, a zero byte, and the compact JSON
request. Requests marked `node` also need explicit consent.

`quantlinks-access identity-init`, `identity-show`, `device-request`,
`device-inspect`, `device-enroll`, `device-remove`, `device-recover`, and
`identity-publish` manage this lifecycle in a `--home` directory outside the
daemon state. Recovery replaces every enrolled device. In all cases removed
devices keep access to content encrypted to them earlier.

A node advertises up to ten hosted directories in its signed service catalog
as descriptors with ids `directory:N`, kind `other`, and locator
`qldir://<identity>/<version>/<digest>`. Linked nodes send that catalog, then
fetch each newer body. Exchange messages are JSON of at most 256 KiB tagged by
`type`: `catalog`, `fetch`, or `body`. A node keeps a body only if it asked for
it, the catalog came from its signer, and the body names that same peer as
host. Learned directories never open a local mailbox.

Clients that negotiate `identities` call `resolve-identity`. It needs the
directory resolve capability on the `mailbox` resource equal to the identity
identifier. The answer carries the newest directory and the newest advertised
pointer. `DirectoryResolver` records the newest mark of each identity in the
client state before use and refuses lower versions, conflicting bodies, expired
directories, and directories behind an advertised pointer.

### Headless administration

`offline-init` creates the owner key on a separate device and `trust-owner`
installs only its public key on the node. `admin-export` captures public node
state. `offline-sign --export FILE --bundle OUT -- <command>` runs a CLI
command against that export and writes its signed requests to a bundle, which
`admin-submit` applies on the node. Bundles accept only requests that carry a
signature and hold no secret.

## Owner approval

Each managed field in a resource schema is declared `routine` or
`owner-approval`. A field without a declaration needs approval. These fields
always need it: `verified` and `blocked` on peers, and `region_preset`,
`frequency_hz`, `bandwidth_khz`, `tx_power_dbm`, `spreading_factor`,
`coding_rate`, `device`, and `kind` on radios.

When a change touches such a field, a client that negotiated `approvals`
receives an `operation` response in state `pending` instead of an applied
change. Other clients receive `approval-required`.

The owner may extend review with `quantlinks-access presence-set FILE`.
Each key defaults to false:

- `enrollment`: adding a device to a hosted directory needs approval.
  Publishing a directory through the admin endpoint then needs a
  `DirectoryConsent` signed for that exact directory, which the CLI adds when
  given the owner passphrase. Removals stay immediate.
- `grant_requests` and `invitation_requests`: clients holding the
  `access-request` capability on node resource `node` may propose a grant or a
  remote invitation.

`propose-operation` submits a `change`, `enrollment`, `grant`, or
`invitation`. `get-operation`, `cancel-operation`, and `list-operations`
reach only operations requested under the caller's grant. A client may hold
four open operations and a node 32. A decision is due within 300 seconds.

A pending operation holds `id`, `service`, `grant_id`, `requested_by`,
`resource`, `revision`, `operation`, `requested_at`, and `expires_at`. Its
digest is the hex SHA-384 over `quantlinks.access.operation.v2`, a zero byte,
and the compact JSON body in that order. The `type` field comes first inside
`operation`.

`pending-operations` and the desktop review panel recompute the digest and
show each current and proposed value. `approve-operation ID --digest DIGEST`
and `deny-operation` sign only the operation the owner reviewed, given at
least 16 digits of its digest. Signing goes through a `PresenceProvider`. The
default provider unlocks the passphrase keystore.

A decision signs `id`, `service`, `grant_id`, `resource`, `revision`,
`digest`, `approved`, `artifact`, and `expires_at` with the domain
`quantlinks.access.operation-decision.v2`. `artifact` is the digest, in the
same domain, of the accompanying grant or invitation, or of `{"type":"none"}`.
The node checks the signature and every binding, consumes the decision, then
checks the requester's grant and the revision again before executing. Replay,
alteration, expiry, cancellation, revocation, and a stale revision all leave
the resource unchanged. Pending operations live in memory and are dropped on
restart, so a captured decision cannot be reused afterwards.

`remote-enable` and `remote-disable` are owner-signed commands.

## Application relay and path reporting

`quantlinks-access relay-set FILE` approves application endpoints with an
owner-signed command. `endpoints` lists `service_id`, `host` (the key
identifier of the hosting application), `kind`, optional `limits`, and
`shared`. `peers` lists the mesh nodes streams may be exchanged with. Both
nodes must list each other, and the endpoint must be `shared`.

| Kind | Clients | Frame | Window | Idle | Window ceiling | Idle ceiling |
| --- | --- | --- | --- | --- | --- | --- |
| `generic` | 8 | 16 KiB | 256 KiB | 120 s | 1 MiB | 3600 s |
| `messages` | 16 | 8 KiB | 64 KiB | 600 s | 256 KiB | 3600 s |
| `control` | 4 | 4 KiB | 64 KiB | 60 s | 128 KiB | 600 s |
| `live-media` | 8 | 8 KiB | 128 KiB | 30 s | 512 KiB | 120 s |

An endpoint serves 1 to 64 clients with frames of 2 to 64 KiB, at most half
the window, windows from 64 KiB, and lifetimes up to one day. A node carries
64 streams, 16 per grant, and 16 per peer. Establishment has 15 seconds.

Clients that negotiated `application-relay` send the `relay` method with an
`op`. `host`, `accept`, and `decline` need `service-register` and the approved
host key on `service:ID`. `open` and `probe` need `service-read` on
`service:ID`, or on `service:ID@NODE` for another node. `list` shows the
endpoints the caller may use. `host`, `accept`, and `open` return a single-use
service ticket for a data channel. A refusal the node can explain is a
`relay` reply of result `refused`. Streams are never stored for later.

### Relay frames

After the data handshake each frame is a u32 big-endian length, which counts
the tag, then a tag byte and a nonempty body.

| Tag | Name | Body |
| --- | --- | --- |
| 1 | Data | opaque bytes |
| 2 | Credit | u32 above zero |
| 3 | End | u8 reason |
| 4 | Ready | JSON |
| 5 | Path | JSON |
| 6 | Listening | JSON |
| 7 | Incoming | JSON |
| 8 | Notice | signed epoch notice |
| 9 | Call | JSON, between nodes only |

Reasons count from zero: `closed`, `unavailable`, `busy`, `declined`,
`timed-out`, `idle`, `expired`, `disconnected`, `revoked`, `withdrawn`,
`violation`, `no-path`, `unsuitable`, `path-lost`. Applications send Data,
Credit, `closed`, and, from a host, `declined`. Other reasons from an
application become `disconnected`.

Each data frame costs its length in credit, at least 512. The receiver returns
credit once the application takes the data. Exceeding the window or returning
too much ends the stream. `closed` delivers queued data first; every other end
discards it. The node re-checks authorization for every frame. On mesh links
streams take turns one segment at a time.

### End-to-end protection

Handshake messages travel in data frames behind a byte that is 1 while more
follows and 0 on the last part. Each message, at most 24 KiB, is an ML-DSA-87
signature followed by compact JSON.

1. The caller signs `quantlinks.access.relay-hello.v1`, a zero byte, and JSON
   `terms`, `caller`, `ephemeral`, `fresh`. `terms` holds `version` (1),
   `call`, `service_id`, `kind`, `limits`, and `host`. `ephemeral` is a fresh
   ML-KEM-1024 key.
2. The host checks the terms against `Ready` and answers with JSON `host`,
   `encapsulated`, signed under `quantlinks.access.relay-reply.v1`, a zero
   byte, and the SHA-384 of the first message.
3. The transcript is SHA-384 of that context and the second message.
   HKDF-SHA-384 with the transcript as salt and `quantlinks.access.relay.v1/`
   plus `caller`, `host`, or `export` yields three 32-byte keys.
4. Records seal one type byte (0 confirm, 1 data, 2 close) with AES-256-GCM.
   Associated data is `quantlinks.access.relay-record.v1`, a zero byte, the
   transcript, and the u64 position. The caller confirms first, then the host.

An end that reports `closed` without an authenticated close record counts as
disconnected. A caller that pins no host key trusts the node to name it.

Between nodes relay frames fill the Stream kind: a 16-byte id, a type, and
either `1 u32 sequence` with up to 1200 bytes, `2 u32 next, u64 bitmap`,
`3` liveness, or `4 u8 reason`.

### Path reports

A report lists legs of kind `application-data`, `headless-relay`, or `mesh`.
Scope, relays, unknown hops, usability, total time, and bottleneck are derived
from those legs, and receivers reject a summary that contradicts them.
`fast_path` states what the daemon observed for the peer's host; streams
themselves always use mesh-link sessions.

`requires` may set `max_rtt_ms`, `widest`, `max_relays`, `known_hops`,
`direct_fast_path`, and `end_on_degrade`. An unmeasured leg fails a time
limit. Later changes, including time changes of half and at least 50 ms, are
sent as Path frames. With `end_on_degrade` a change that fails the
requirements ends the stream.

`LiveMedia` in the SDK carries `net-media` frames, keyed from the exported
secret, over a `live-media` stream. The sender drops a frame before sealing
when credit does not arrive in time.

## Transport admission and binding

Control, data, and pairing travel on `quantlinks/access-control/2`,
`quantlinks/access-data/2`, and `quantlinks/access-pairing/2`. Older ALPNs are
refused. Each QUIC connection carries exactly one bidirectional stream. On a
data connection the client first sends one zero byte. The client's TLS
configuration trusts only the pinned certificate under the name
`quantlinks-access`.

Every proof sent over QUIC covers the 48-byte TLS exporter for label
`EXPORTER-quantlinks-access-v1` and context `quantlinks.integration.v1`. A QUIC
channel without an exporter is refused. A remote applicant signs its pairing
request the same way. The server sends no session tickets, stores no sessions,
and accepts no early data. Migration, multipath, NAT traversal, datagrams, and
observed-address reports are off.

The listener answers every new connection with a stateless retry before it
spends any handshake state. A source is one IPv4 address or one IPv6 /64.

These are the default limits for remote and local listeners:

- Connections: 192 remote (64 per source), 128 local.
- Reserved for control: 48 remote (16 per source), 32 local.
- Pairing connections: 8 remote.
- Unfinished handshakes: 32 (12 per remote source). A quarter of them is kept
  for control.
- Handshake rate: 128 per second remote (48 per source), 256 local.
- Signature operations before authentication: four at a time and 512 per
  second remote, 1024 local. Each rate allows a burst of two seconds.
- Whole handshake deadline: 10 seconds from the first proven packet.
- Frames before authentication: 128 KiB. Polls on a pairing connection: 1 KiB.
  Bytes are allocated as they arrive.
- QUIC buffers: 1 MiB per connection in each direction, 32 KiB of handshake
  data, and at most 2 MiB queued before admission.

A connection refused by these limits closes. Clients treat an explicit refusal
as a transport failure and may retry later. An idle control connection closes
when its 300-second session ends, and any disconnect removes the session.

The remote listener starts off. The daemon stores the owner's signed
`SetRemote` command and verifies its signature and node binding again at every
start. Only the address in that command is restored. An address that failed to
bind when requested is forgotten. One that is unavailable at a later start
leaves the listener off, keeps the command, and is recorded in the audit log.

Locally, Unix hands each data channel over as an unnamed socket pair through
`SCM_RIGHTS`. Windows announces a fresh single-instance pipe and a one-time
token on the control pipe. Every pipe has the DACL `D:P(A;;FA;;;SY)(A;;FA;;;OW)`
and rejects remote clients. The server accepts a data pipe connection only from
the process that holds the control pipe, and the client checks that the same
server process answers.

## Current integration status

The integration path is implemented end to end for files, recorded media
ranges, resources, pairing, and revocation:

- `node-daemon` owns a real resource provider for node, interface, and radio
  resources. Interface edits use the daemon's validation, policy, journal,
  host, and mesh-registry path under one lock; stale and direct-owner edits
  conflict. Observation comes from the live runtime objects.
- Access authority, resources, objects, outbox entries, and monotonic
  revocation epochs are persisted through signed atomic state, immutable
  object files, staging files, quotas, and range pins.
- `quantlinks-access` is the owner CLI. Its owner key is purpose-specific and
  passphrase-protected in `net-keystore`; the daemon receives only public
  commitments and owner-signed grants, revocations, and invitations.
- Pairing has dedicated local and QUIC endpoints. Approval consumes a bounded
  pending request atomically only with a valid owner signature bound to the
  daemon's service key.
- Production local transfers pass a socket pair through Unix descriptor
  passing; Windows creates one unique user-scoped named pipe per transfer with
  a one-time token, bound to the client process. There is no fixed
  discoverable data endpoint.
- Remote control, data, and pairing use separate mutually authenticated QUIC
  ALPNs, pinned certificates, connection-exporter-bound proofs, no zero-RTT,
  and per-address and total admission limits. The listener is off until an
  owner-signed command enables an address, and that choice survives restart.
- Encrypted objects travel between directly linked nodes as described above.
  Personal endpoints remain ciphertext at relays; devices decrypt locally.
- `quantlinks-access-client` exposes the typed client SDK and verifies/opens
  objects before atomically saving to an application-chosen path.

- Interactive application streams and live media cross the same nodes under
  the relay rules above and leave file and recorded-media guarantees intact.

Desktop owner UI surfaces call the same
owner-CLI/admin records; they must never receive owner private keys.
