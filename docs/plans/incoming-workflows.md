# Incoming workflows, VPN groups, media sessions, and sites

Status: implemented on the daemon workflow API; see `docs/decisions/0043` through `0047` and `docs/workflows/`.

This plan turns the agreed product decisions into shippable work. It covers
incoming request handling, file lifecycle, VPN membership and administration,
media sessions, contact controls, and site hosting/discovery.

## Product decisions

- Incoming files require recipient acceptance by default. The requirement can
  be disabled per contact; automatic transfers still enter quarantine and are
  verified before they enter Shared Files.
- Deleting a message with attached files prompts to remove the files from
  Shared Files, checked by default. Deleting a message affects only the local
  user's copy.
- Removing a file from Shared Files removes the file and replaces every
  message attachment that references it with a non-clickable placeholder.
  Workload-transfer files with no message reference are removed without a
  placeholder. Bytes are deleted when no other file record uses them.
- A VPN has one owner. The owner appoints and removes administrators, controls
  ownership transfer, and deletes the network. Ownership transfer requires the
  successor's acceptance. The owner does not implicitly get connection access.
- Administrators are sub-owners: they add and remove ordinary members, grant
  and revoke connection access for anyone including themselves, operate
  gateways, disconnect sessions, and start or stop the service. Neither role is
  automatically a connector, but either can obtain access explicitly.
- Administrators can add group VPN members without approval from existing
  members. The invited identity must accept. Existing members are notified.
- Blocking is a local identity block that covers messages, transfers,
  invitations, media requests, and site listings. It is not a network ban.
- Media covers asynchronous voice notes, asynchronous video notes,
  push-to-talk, and one-way live video.
- VPN and media capture are release-gated on macOS, Windows, and Linux.
- Sites have stable signed addresses distinct from share links. A directory is
  published as a site, not converted into an opaque share link.
- Site preview renders untrusted content in an isolated origin without access
  to application APIs.
- A sender can be added to contacts or blocked from their identity details,
  whether or not they are already a contact.
- Contact and peer details list hosted sites that the publisher made visible
  to the viewer. Site visibility is publisher-controlled.

## Architecture

### Shared requests and notifications

Requests are persisted records with an actor, recipient, kind, payload
reference, state, expiry, and idempotency key. Accepting a request invokes a
typed handler. Notifications are derived from request state so all clients see
the same read/dismiss state.

### Files and messages

Files use three layers: immutable stored bytes, a per-user file record shown in
Shared Files, and message attachment references. Removing a file record removes
all references to it and turns them into removed placeholders. Message
deletion can remove an unreferenced file record, or retain it in Shared Files.
Blob garbage collection counts references from all file records.

### VPN control plane

A VPN network is independent of who created it and of its data-plane topology.
It records a stable identifier, owner, administrators, members, separate
connection grants, network policy, gateways, routes, and a monotonically
increasing membership epoch. The following authority checks are enforced
before every mutation:

- owners may appoint/remove administrators, transfer ownership, and delete;
- administrators may add/remove ordinary members and grant/revoke connection
  access, including for themselves;
- administrators may operate services and revoke/disconnect sessions but may
  not change the owner or administrator roster;
- only identities holding an effective connection grant may connect;
- membership or grant revocation advances the epoch and invalidates sessions;
- policy changes that redirect traffic require affected connectors to accept
  the new policy before reconnecting.

Ownership transfer is a pending two-party request. A network always has one
owner. A sole owner cannot leave or remove themselves without an accepted
transfer.

### Media

A session request records the peer, selected mode, requested media directions,
and expiry. Capture starts only after recipient acceptance and local device
permission, in a visible session with explicit stop controls. Stopping or
losing the session releases devices and stops capture. Sessions are not
recorded by default. Unsupported modes and unavailable capabilities are
explained rather than offered.

### Sites and identity controls

Publishing a directory validates paths and limits, creates a signed manifest,
and exposes a stable site address. The viewer renders in a sandboxed origin.
Share links are resolved as their own capability and must open or report a
specific failure.

Contacts and blocks are keyed by verified identity. Blocks are checked before
requests enter the inbox. Contact/peer site lists contain only publications
authorized for the viewer.

## Delivery slices

The first implementation slice is in this branch. Checked items are implemented
and covered by tests; unchecked items remain required before the plan is
complete.

1. [x] Incoming transfer notification and the transfer review surface.
2. [x] Server-issued transfer offers, acceptance before import, transport-level
   cancellation, and quarantine imported files.
3. [x] Received attachment acceptance before Shared Files indexing,
   auto-accept per contact, Shared Files removal confirmation, placeholder
   rendering, and message deletion with the file-removal prompt.
4. [x] Add-contact and block-sender actions from inbound messages; blocked
   contacts are filtered by daemon message listing.
5. [x] Enforce blocks for requests, sites, and sessions before they enter the
   daemon inbox; the local non-contact block list still needs to be replaced by
   a single daemon identity policy.
6. [x] VPN network records, invitation/add-member flow, owner and administrator
   authority checks, separate connection grants, ownership transfer, epoch
   increments, and service/connect/remove controls.
7. [x] Persist workflow state, including VPN networks, in the daemon workspace
   store and restore it across reloads.
8. [x] Synchronize signed VPN membership events between members and enforce
   grants/epochs in the VPN data plane.
9. [x] Media request/accept/decline/stop flow for all four modes, including
   local device capture, preview, permission errors, and teardown on stop.
10. [x] Media transport, codec pipeline, and recipient consent over the network.
11. [x] Directory hosting presented with a `p2p://site/...` UI address,
    audience controls, an isolated sandboxed preview that loads the actual site
    root document, and peer site listings from signed contact descriptors.
12. [x] Publish a signed site manifest and stable site identifier instead of a
    share record, resolve all relative site assets in preview, resolve
    `p2p://share/...` to content, and enforce site visibility in the directory.
13. [x] Per-contact file acceptance setting, checked by default, applied before
    received attachments enter Shared Files.
14. [x] Apply acceptance and quarantine inside daemon delivery rather than the
    renderer, and retain verified transfers through restart.
15. [x] Platform packaging and capability gates for macOS, Windows, and Linux,
    including signed installers, TUN setup, and capture permissions.

## Verification

- Permission matrix tests: owner, administrator, connector, non-member;
  self-grant, administrator removal, sole-owner transfer, stale epoch, and
  revoked-session denial.
- File lifecycle tests: multi-message references, deduplicated bytes, delete
  prompt defaults, placeholders across all references, and workload sources.
- Persistence/restart tests for requests, networks, grants, blocks, and sites.
- Browser tests for notifications, transfer acceptance/cancellation/clearing,
  contact/block actions, VPN controls, media consent/stop, site preview
  isolation, and peer site visibility.
- Packaged build tests on all three desktop targets before VPN or media capture
  is marked available.
