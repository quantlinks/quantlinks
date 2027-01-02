# Contacts (`contacts.*`)

The daemon owns contacts, contact links, endpoint binding, verification, safety numbers, and service lookup. Clients call these operations through `WorkflowCall` or `netctl workflow <op> --args JSON`. No `contacts.*` operation uses a payload, and the feature creates no request kinds.

## Identity

A contact is identified by its 32-hex mesh endpoint. Contacts created through `contacts.add` use that endpoint as their stored key. Older contacts keep their original `peer` key; wherever an operation takes `id`, pass either the endpoint or that legacy key.

Names never grant trust. `claimed_name` and the `peer` value of an older link are labels only.

## Contact object

```json
{
  "id": "<endpoint, or the legacy key when unbound>",
  "endpoint": "<32 hex, empty when unbound>",
  "peer": "<stored legacy key>",
  "label": "Mira",
  "petname": "Mira",
  "claimed_name": "mira-laptop",
  "note": "",
  "authenticated": true,
  "verified": false,
  "blocked": false,
  "auto_accept": false,
  "created_at_ms": 0,
  "presence": "online | connecting | unsupported | offline",
  "online": true,
  "rtt_ms": 12,
  "conversation_id": "<endpoint, or unverified:<peer> when unbound>",
  "safety_number": "<60 digits in 12 groups, or null>",
  "link": "<p2p://contact link, or null>",
  "services": [
    {"id": "chat", "kind": "chat", "label": "", "locator": "", "published_at_ms": 0,
     "expires_at_ms": 0, "owner_did": "did:key:...", "sequence": 1}
  ]
}
```

`authenticated` means the contact is bound to an endpoint. `verified` means the user confirmed the safety number. `services` is empty for blocked contacts.

## Links

The daemon generates `p2p://contact?peer=<endpoint>&name=<name>&endpoint=<endpoint>`. The parser also accepts older links where `peer` is a name, `did` instead of `peer`, a bare endpoint, and a bare `did:key`. Links are unsigned, so show `contacts.link.preview` before adding one.

Link errors: empty or over 8192 bytes, another scheme or host, malformed encoding, a repeated field, an invalid endpoint or name, a `peer` identity that disagrees with `endpoint`, or no endpoint identity at all.

## Safety number

There is one scheme, `quantlinks.contact.safety-number.v2`. It is derived only from the two endpoints and is identical on both nodes. There is no per-node number to show on its own; show the endpoint or link there instead. Unbound contacts have no safety number.

## Rebinding

An error containing `rebind_required` means the user must confirm before an existing contact moves to another endpoint. Any change of endpoint clears `verified`, the claimed name, and automatic acceptance for the old endpoint. Messages stay in the conversation of the endpoint that sent them. A block on the old endpoint remains in force.

## Operations

### `contacts.list`
Args: `{}`. Result: `{contacts: [Contact], migrated: bool, limit: 4096}`, sorted by label. `migrated` tells whether `contacts.migrate` has run.

### `contacts.get`
Args: `{id}`. Result: `{contact}`. Error: `contact not found`.

### `contacts.link.get`
Args: `{id?}`. Without `id`, returns this node's link. With `id`, returns a link for that contact carrying only its claimed name. Result: `{link, endpoint, name}`. Errors: no local identity, unknown or unbound contact.

### `contacts.link.preview`
Args: `{link}`. Parses a link without changing anything. Result:
`{endpoint, claimed_name, legacy_peer, link, is_self, blocked, safety_number, existing, rebind_required, conflict}`.
`link` is the normalized form. `existing` is the contact already bound to this endpoint, or null. `conflict` is another contact whose legacy key equals the link's claimed `peer`, or null. Errors: link errors.

### `contacts.add`
Args: `{link? , endpoint?, petname?, claimed_name?, note?, confirm_rebind?, separate?}`. Give `link` or `endpoint`. `claimed_name` applies only when the link has no name. Adding a known endpoint keeps its petname unless a new one is given.

When the link conflicts with a legacy contact, the call fails with `rebind_required` unless `confirm_rebind: true` (move that contact) or `separate: true` (create a new contact).

Result: `{created, rebound, contact}`. Errors: link errors, mismatched link and endpoint, own endpoint, blocked endpoint, invalid name (over 64 bytes) or note (over 256 bytes), contact limit.

### `contacts.update`
Args: `{id, petname?, note?}`. Result: `{contact}`. Errors: unknown contact, empty or invalid petname, invalid note.

### `contacts.rebind`
Args: `{id, endpoint, confirm}`. Binds or moves a contact. Result: `{changed, previous_endpoint, contact}`. Errors: `rebind_required` without `confirm: true`, unknown contact, invalid, own, or blocked endpoint, endpoint owned by another contact.

### `contacts.verify`
Args: `{id, verified?, safety_number?}`. `verified` defaults to true. When `safety_number` is given it must match; pass the number the user saw so a concurrent rebind cannot be verified by mistake. Result: `{contact}`. Errors: unknown, unbound, or blocked contact, mismatched number.

### `contacts.safety.get`
Args: `{id}` or `{endpoint}`. Works for non-contacts too. Result: `{scheme, safety_number, local_endpoint, endpoint, verified}`. Errors: unbound contact, invalid endpoint, own endpoint, no local identity.

### `contacts.remove`
Args: `{id}`. Result: `{removed: true}`. Blocks and message history are kept. Error: unknown contact.

### `contacts.block`, `contacts.unblock`
Args: `{id}`. Delegates to `policy.block` and `policy.unblock` and also accepts non-contact endpoints. Result: `{blocked, peer, contact}` with `contact` null for non-contacts.

### `contacts.services.get`
Args: `{id}` or `{endpoint}`. Looks up signed, unexpired services by endpoint. Result: `{endpoint, services}`. Error: unbound contact or invalid endpoint.

### `contacts.services.refresh`
Args: `{id}` or `{endpoint}`. Asks a connected peer for a fresh catalog. Result: `{endpoint, requested, services}`. `services` is the current cache; when `requested` is true the answer arrives shortly and bumps the system revision.

### `contacts.migrate`
Args: `{endpoints: {"<legacy peer>": "<endpoint>"}}`, the contents of the retired browser cache. Binds only existing, unbound contacts and clears their verification. It runs once per node. An empty map does nothing and does not use up the run.

Result: `{already_migrated, migrated: [{peer, endpoint}], skipped: [{peer, reason}]}`. Reasons: `invalid_endpoint`, `unknown_contact`, `self`, `unchanged`, `conflict`, `duplicate`. Delete the browser cache after any successful call. Error: more than 4096 entries.

## Directory

### `peers.list`
Args: `{}`. Result: `{peers: [Peer], limit: 4096}`. Each row is one saved contact or discovered peer. The daemon unions contacts, live links, chat conversations, transfer counterparts, known site publishers, and blocked identities. Clients should render this list rather than assembling it from other snapshots.

```json
{
  "id": "<endpoint, or the legacy key when unbound>",
  "endpoint": "<32 hex, empty when unbound>",
  "peer": "<stored key or discovered id>",
  "label": "Mira",
  "claimed_name": "",
  "contact": true,
  "discovered": false,
  "blocked": false,
  "verified": false,
  "presence": "online | connecting | unsupported | offline | unknown",
  "online": true,
  "rtt_ms": 12,
  "unread": 0,
  "last_activity_ms": 0,
  "last_message": "",
  "service_kinds": ["chat", "site"],
  "conversation_id": "<endpoint, or unverified:<peer> when unbound>"
}
```

Rows sort by unread count, then last activity, then saved contacts before discovered peers, then label. The same identity is one row: a saved contact absorbs its endpoint, legacy peer name, claimed name, and `unverified:` conversations for those names. Blocked rows stay in the list so the client can filter them.

### `sites.publishers.list`
Args: `{}`. Result: `{peers: [<endpoint>]}` of publishers whose site listings are known locally. Blocked publishers are omitted.

## Snapshot

`system.snapshot.contacts` is `{count, verified, unbound, online, migrated}`.
`system.snapshot.peers` is `{count}`.

## Peer exchange

Contacts exchange signed service catalogs (`contacts.catalog`) when they connect. Catalogs are accepted only from contacts and only when signed by the sending endpoint.

## Legacy RPC

`MutateContact` `upsert` refuses to move a bound contact to another endpoint with `rebind_required`. The `rebind` action performs the confirmed move. Services in the legacy workspace listing are also looked up by endpoint.
