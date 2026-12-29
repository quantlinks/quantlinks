# Third-party access and object delivery

This document specifies version 2 of the protocol third-party applications use
to reach a quantlinks node. It is separate from the owner `net-api` session
API. The [reference](access-reference.md) and the JSON Schema in
`docs/access-schema.json` define every message. Executable examples are in
`docs/vectors/access-v2.json`. To set up a node, see the
[operator guide](operator-guide.md#connect-third-party-applications).

## Planes and keys

Four planes stay apart:

- **Owner administration** creates authority. The owner access key signs
  grants, revocations, invitations, and commands. It lives in an owner's
  keystore and the node holds only its public half.
- **Application control** carries bounded requests from a paired application
  and answers them within that application's grant.
- **Application data** moves bulk bytes and streams on channels opened one at
  a time with a single-use ticket.
- **Mesh delivery** carries sealed objects and relayed streams between nodes.

Each key has one purpose. The owner access key issues authority. The node's
service key answers handshakes and signs tickets, deliveries, and epoch
notices. An application key authenticates one application. Content encryption
keys belong to devices or enrolled services. An access grant confers no
`net-api` session and no right to decrypt.

A grant names capabilities and exact resource identifiers or owner-selected
resource classes. Grants cannot be delegated. A session is derived from a
grant for one authenticated connection and is bound to a SHA-384 digest of the
handshake transcript. Authorization checks that binding, session expiry, grant
expiry, and revocation for every request.

## Wire format

### Encoding

- Signatures are ML-DSA-87, key agreement is ML-KEM-1024, digests are SHA-384,
  and sealing is AES-256-GCM. Integers outside JSON are big-endian. Times are
  Unix seconds.
- The identifier of a signing key is the lowercase hex SHA-384 of its public
  bytes. The identifier of an encryption key uses the first 16 digest bytes.
- Fields the schema marks `base64url` use the URL-safe alphabet of RFC 4648
  without padding. Decoders reject padding and stray bits. Other keys,
  signatures, and nonces are JSON arrays of byte values.
- Canonical JSON has no whitespace and writes object fields in the schema's
  `x-order`. A required field with a `default` is written even when the sender
  left it out. A field outside `required` is left out when it is null, false,
  or an empty map. Map keys and set members (`uniqueItems`) are sorted by their
  UTF-8 bytes. Strings escape only quotes, backslashes, and control characters.
- Every signature and domain-separated digest starts with its separator and
  one zero byte. Below, `S(name)` means `quantlinks.` + `name` + `\0`.

### Framing and endpoints

A frame is a u32 length and one JSON value. Empty frames and frames over the
limit end the connection. Limits are listed in the reference.

On Unix the control socket is `access/control` inside the node's state
directory. Pairing uses `netd-access-pairing.sock` and administration
`netd-access-admin.sock` in the same directory. Each of those two exchanges one
newline-terminated JSON request and reply per connection. On Windows the
control pipe is `\\.\pipe\quantlinks-access-` followed by the 16-digit hex
FNV-1a 64 hash of the bytes of that control path.

### Handshake and negotiation

1. The client sends `ClientHello` with `version` 2, its grant id and key, a
   fresh nonce, and up to 64 capability names of at most 64 bytes.
2. The server refuses any other version by closing. It keeps the offered
   capabilities it supports, once each and in the offered order, and ignores
   the rest. It signs `S(integration.challenge.v1)` +
   `[hello, owner, server, [server_nonce, capabilities]]`.
3. The client checks that `owner` and `server` match its grant and that every
   chosen capability was offered. It signs `S(integration.proof.v1)` +
   `[hello, server_nonce, capabilities]`. Over QUIC the message continues with
   `\0exporter\0` and the raw exporter.
4. The server answers with `Welcome`, or closes. The session binding is
   SHA-384 of `S(integration.binding.v1)` + the proof message, again followed
   over QUIC by `\0exporter\0` and the exporter.

Each `Request` then receives one `Response`. A method that needs a capability
the session did not negotiate returns `unsupported` before anything changes. A
request that cannot be decoded, including one with an unknown method, closes
the connection without effect. `close` ends the session.

### Errors

Errors carry a stable `code`:

- `authentication`, `binding-mismatch`: a proof, signature, or binding failed.
- `expired`: the session or grant lapsed. Open a new session or obtain a grant.
- `revoked`: the grant is gone for good. Sessions with `revocation-epoch`
  receive a signed `epoch-notice` instead.
- `denied`: the rules in force do not allow the request.
- `invalid`: the request breaks a rule of its method.
- `conflict`: state changed underneath, or a relay limit applies. Read again
  before retrying.
- `approval-required`: the owner must approve and `approvals` was not agreed.
- `unsupported`: the capability was not negotiated.
- `internal`: a cryptographic or storage failure on the node.

An error response leaves the session open.

### Signed authority

Brackets denote compact JSON arrays. Fields taken into an array keep their
canonical order.

| Record | Signed bytes after the separator |
| --- | --- |
| Grant (`integration.grant.v1`) | `GrantBody` |
| Revocation (`integration.revocation.v1`) | every field but `signature`, as an array |
| Transfer ticket (`integration.ticket.v1`) | as above |
| Stream ticket (`integration.stream-ticket.v1`) | as above |
| Invitation (`integration.invitation.v1`) | as above |
| Service enrollment (`integration.service-enrollment.v1`) | as above |
| Directory binding (`integration.directory-binding.v1`) | as above |
| Pairing approval (`integration.pairing.v1`) | `PairingTranscript`, then the grant id |
| Remote pairing (`access.pairing-proof.v2`) | `[invitation id, PairingRequest, exporter]` |
| Owner command (`access.command.v1`) | the exact bytes of `body` |
| Directory consent (`access.directory-consent.v1`) | `[service id, mailbox, DirectoryMark, expires_at]` |

A grant id is the hex of the first 24 bytes of the SHA-384 of the grant's
signed bytes. A grant is invalid at or after `expires_at`. A rule needs at
least one selector of a kind its capability applies to:

| Capabilities | Kinds |
| --- | --- |
| `network-observe` | `node`, `interface`, `link` |
| `interface-read`, `interface-configure` | `interface` |
| `radio-read`, `radio-configure` | `radio` |
| `peer-read`, `contact-manage` | `peer` |
| `path-read` | `path` |
| `access-request` | `node` |
| `service-read`, `service-register` | `service` |
| `object-list`, `directory-resolve`, `directory-publish` | `mailbox` |
| `object-transfer`, `object-send` | `object`, `mailbox` |

An `object` selector names `object:` followed by the object id in hex.

A revocation record has an epoch above zero and at most 4096 grants. Its
digest is the SHA-384 of its signed bytes. An owner command holds at most
512 KiB and may expire at most seven days ahead.

## Attenuation

Because grants cannot be delegated, attenuation narrows one session. A client
that negotiated `session-attenuation` sends `attenuate` with at most 64 rules
of at most 64 selectors. Each selector must lie inside a selector now in force
for the same capability: the same kind, and the same id unless the held
selector covers the whole kind. Otherwise the answer is `denied` and nothing
changes. An empty list is allowed.

Narrowing lasts for the life of the session and only goes further down. The
grant and other sessions keep their authority. A narrowed session sees only
pending operations it could have proposed. Tickets issued before narrowing
stay valid for the one use they were issued for, so narrow first.
`ReconnectingClient` repeats the narrowing on every new session before sending
another request.

## Pairing and transport

Pairing produces a six-digit authenticating string. Take the SHA-384 of
`S(integration.sas.v1)` + `PairingTranscript`, fold its first eight bytes into
a wrapping u32 as `v = v * 257 + byte`, and print `v % 1000000`. The client
checks that the transcript's `server` is the owner it trusts and recomputes the
code. The owner compares the string on the trusted quantlinks surface and in
the application before issuing the grant. There is no trust on first use. The
client accepts a grant only for its own key and pairing id. `netd` opens the
access endpoints once an owner public key is present in `access/owner.pub`.

`invite` records an endpoint of the form `quic://host:port` or `host:port`.
Over QUIC the applicant opens with `RemotePairingHello` and then polls with
`PairingClientRequest` for up to 300 seconds.

Local and remote carriers expose the same protocol and authorization. A
challenge or proof that fails ends the connection. The remote listener is
disabled by default, requires explicit owner configuration, rejects zero-RTT
for authorization, and applies admission limits before parsing or signature
work (see Transport admission and binding).

## Resources and observations

A resource has an opaque identifier and a committed desired revision.
Changes specify the revision the caller saw and fields managed by a typed
operation. Unknown, unmanaged, and secret fields are rejected. Secrets use a
separate write-only operation and never appear in snapshots, change events,
errors, or audit.

`path:ENDPOINT` and `link:ENDPOINT` resources describe current routes. `carrier`
is `mesh-link` for a live session with a direct peer, which is the route
delivery uses, or `mesh-route` for an entry of the routing table. A resource
disappears when its route does.

Observation updates do not advance the desired revision. Watch history is
bounded; a client whose sequence has fallen out declines to guess and receives
a fresh filtered snapshot. Resource authorization filters snapshots and events
before they enter a client queue.

## Content termination

A `service-terminated` object names a service or node as recipient. Such a
node can decrypt it. The application downloads plaintext through the protected
data channel in a delivery signed by the node's service key, so the server is
inside the content trust boundary.

A `personal-endpoint` object names a personal identity mailbox. Senders verify
a signed device directory and wrap a fresh object content key with ML-KEM-1024
to each listed device key. The sender signs the object header, which commits
to every chunk, so any range can be verified on its own.

A relay may verify storage, enforce quotas, and return ciphertext without
knowing a device decryption key. Removing a device from a later directory
version prevents new wraps to it. It does not revoke ciphertext or keys already
obtained by that device; recovery must be explicit.

### Object containers

A container is a 12-byte preamble, a header body, a signature, and the chunks
back to back. The preamble is the magic, the u32 body length (at most
512 KiB), and the u32 signature length (4627). Bodies must be canonical JSON
with `version` 2. Content holds 1 byte to 64 MiB in chunks of 256 KiB, the
last one possibly shorter. `chunk_digests` concatenates the SHA-384 of each
chunk as stored.

`encoding` must be `identity`. Compression is unsupported, and a container
naming any other encoding is rejected even when correctly signed. Lengths are
therefore fixed by the header and nothing expands after decryption.

**Objects** (`QLO2`) carry an `ObjectBody` signed by `sender` under
`S(integration.object.v2)`. The object id is the SHA-384 of the signed bytes
followed by the signature. `mailbox` holds 1 to 256 bytes without control
characters. Receivers refuse objects created more than 300 seconds ahead and
objects at or after `expires_at`.

Every sealed record is the suite id `00 01`, kind `05`, `00`, the u32 length of
what follows, a random 12-byte nonce, the ciphertext, and the 16-byte tag. That
adds 36 bytes. The associated data given to AES-GCM is `00 01 05` followed by
the context below.

- The manifest and the chunks use one fresh 32-byte content key. Their context
  is `S(integration.record.v2)`, `manifest` or `chunk`, `\0`, the u64 content
  length, the u64 chunk index (0 for the manifest), and the `Recipient`.
- The manifest seals `ObjectMetadata` of at most 8 KiB. `filename` holds 1 to
  512 bytes without control characters, `media_type` at most 128 printable
  ASCII characters, and `length` must equal the header's. Receivers must not
  treat `filename` as a path.
- Each of 1 to 64 wraps encapsulates to one ML-KEM-1024 key and seals the
  content key under the shared secret, with context `S(integration.wrap.v2)` +
  `[Recipient, recipient_key_id]`.

**Deliveries** (`QLS2`) carry a `DeliveryBody` signed by the node's service key
under `S(integration.service-delivery.v2)`. Their chunks are plaintext and
`object_id` names the object they came from.

## Data transfer

`request-read`, `request-write`, `open-service`, and the relay operations
produce a ticket signed by the service key for one object, mailbox, byte range,
direction, application key, and short lifetime. `request-read` with length 0
asks for the rest of the container. The ticket is not a bearer credential. The
client checks that it matches the request.

Locally a data channel follows the response on the control connection. Unix
sends one zero byte carrying a single socket through `SCM_RIGHTS`. Windows
sends a frame of at most 1 KiB holding `{"pipe", "token"}`. The client checks
that `pipe` starts with `quantlinks-access-data-`, opens
`\\.\pipe\` + `pipe`, and writes the same frame. Over QUIC the client opens a
new data connection.

1. The server sends `StreamChallenge`.
2. The client answers with `DataProof`, signing
   `S(integration.data-proof.v2)` + `[nonce, DataTicket, exporter]` where
   `exporter` is null locally, followed by `\0epochs` when `epochs` is set.
3. The server verifies the ticket and proof, consumes the ticket, checks the
   live grant, and answers with `DataReply` `ready` or `error`.
4. Downloads are the raw bytes of the range, split into 256 KiB segments.
   Uploads are the raw bytes from `ready.offset` to the end, and the server
   answers `stored` once the object is verified and durable. An interrupted
   upload may be parked, so the next `ready` can start later than zero.
   `open-service` streams exchange `StreamFrame` values holding up to 64 KiB.

Authorization is checked again for every segment. A resumed transfer needs a
new ticket. The process receiving a file chooses its own temporary path,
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
`welcome.epoch`, in an `epoch-notice` response after revocation, and on data
channels whose proof sets `epochs`. A revoked client that proves possession
of its key gets a notice in place of a session, with an empty `session_id`.
`watch-epoch` waits up to 20 seconds for a change.

`record` in a notice is the hex digest of the accompanying record, or empty
when there is none. A notice is at most 4 KiB. Clients reject one whose
`owner`, `grant_id`, or `binding` is not theirs, whose record is ahead of its
epoch, or whose `revoked` flag contradicts a record of the same epoch.

On a guarded data channel the binding is the SHA-384 digest of the proof
message, which ends in a zero byte and `epochs`. An `epoch` reply precedes
`ready`. Each download segment starts with a zero byte, or a one byte followed
by that final `epoch` reply. Uploads end with an `epoch` reply, streams with an
`epoch` frame, and relayed streams with a Notice frame. The daemon cancels live data channels as soon as a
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

## Conformance

`docs/access-schema.json` and `docs/access-reference.md` are generated from the
message types. `cargo run -p quantlinks-net-release --bin quantlinks-docs --
references --root . --write` refreshes them, and CI fails when they drift.

Each vector in `docs/vectors/access-v2.json` has a `kind`, an `input`, and an
`expected` result. Keys and binary containers at the top level of an `input`
are usually lowercase hex, and embedded messages keep their wire encoding. The
private device keys in `object-open` vectors exist only for testing. The kinds
`admission`, `admission-source`, `config-intent`, `delivery-envelope`,
`exchange-message`, `ingress`, `operation-review`, `relay-link`, `relay-policy`,
and `store-key` describe node behavior and do not bind clients.

`crates/access-conformance` is a second client written from this document, the
schema, and the vectors. It shares only cryptographic primitives with
`net-access`. `quantlinks-conformance vectors FILE` checks the vectors, and
`quantlinks-conformance scenario NETD` starts a given `netd` binary with
temporary state and runs the reference scenario: pairing, negotiation, personal
and service objects, a stream, attenuation, restart, and revocation. The
scenario needs Unix sockets.

## Components

`netd` serves the protocol and projects node, interface, and radio resources
from its committed configuration and live state. Authority, resources, the
object index, the outbox, and revocation epochs commit in one transaction, and
containers are stored beside that database. `quantlinks-access` is the owner
CLI (see [programs](programs.md)). The `quantlinks-access-client` crate is the
Rust SDK.
