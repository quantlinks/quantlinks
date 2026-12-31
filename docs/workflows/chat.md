# Chat (`chat.*`)

The daemon owns conversations, sending, read state, unread counts, events, drafts, expiry, deletion, and hand-carried exchange. Clients call these operations through `WorkflowCall` or `netctl workflow <op> --args JSON`. Only `chat.exchange.*` uses payloads. The feature creates no request kinds; incoming attachments raise the transfers `file_offer` request.

## Conversation ids

Every message stores a conversation id:

- `<32-hex endpoint>`: a `direct` conversation with an authenticated identity.
- `unverified:<name>`: messages with no authenticated sender. This covers history from before endpoints were recorded, relayed messages, and unsigned frames. Mark these clearly in the UI.
- `self`: notes this node sent to itself.

Messages are never grouped by claimed name. Operations accept these ids, and also the exact legacy key of a contact. `chat.send`, `chat.conversations.get`, `chat.conversations.open`, `chat.draft.get`, `chat.draft.clear`, `chat.expiry.set`, `chat.add_contact`, and `chat.block` accept `peer` in place of `conversation_id`.

## Objects

### Conversation

```json
{
  "id": "", "kind": "direct | unverified | self", "authenticated": true,
  "endpoint": "", "contact_id": null, "is_contact": false, "verified": false,
  "label": "", "claimed_name": "",
  "presence": "online | connecting | unsupported | offline | unknown", "online": false,
  "blocked": false, "can_send": true, "can_attach": true,
  "can_add_contact": true, "can_block": true,
  "unread": 0, "message_count": 0, "last_activity_ms": 0,
  "last_message": {"id": "", "excerpt": "", "outgoing": false, "status": "", "at_ms": 0},
  "has_draft": false, "draft": {},
  "expiry_secs": 0, "effective_expiry_secs": 2592000
}
```

`last_message` is null when empty. `claimed_name` is self-reported. An unverified thread whose name is an endpoint, or the key of a now-bound contact, is read-only.

### Message

```json
{
  "id": "<32 hex>", "conversation_id": "", "seq": 1,
  "direction": "inbound | outbound", "outgoing": false,
  "sender": "<authenticated endpoint, or empty>", "sender_label": "", "claimed_name": "",
  "authenticated": true, "text": "", "status": "received", "envelope": "e3",
  "created_ms": 0, "received_ms": 0, "expires_ms": 0,
  "read": false, "receipt_sent": false,
  "reply": {"id": "", "missing": false, "excerpt": "", "sender_label": "", "outgoing": true},
  "attachments": [], "can_add_contact": false, "can_block": true
}
```

Order messages by `seq`, the local arrival order. `created_ms` comes from the sender's clock. `status` is `preparing`, `queued`, `transmitting`, `transmitted`, `delivered`, `read`, `received`, `expired`, or `failed`. `read` is local state; `receipt_sent` says whether a read receipt was queued. `reply` is null or refers to a message in the same conversation; `missing` is true when that message is gone. Render `text` as plain text.

### Attachment

```json
{
  "ref": "", "attachment_id": null, "transfer_id": null, "request_id": null,
  "name": "", "mime": "", "size": 0, "purpose": "attachment | voice_note | video_note",
  "state": "available", "removed": false, "available": true,
  "can_accept": false, "can_cancel": false, "bytes_transferred": 0, "reason": null
}
```

`state` is `available`, `removed`, `unavailable` (no matching transfer is known), or a transfer state: `pending`, `sending`, `receiving`, `verifying`, `declined`, `cancelled`, `failed`, `expired`. Show a non-clickable placeholder when `removed`. Use `transfers.read`, `transfers.save`, `transfers.accept`, `transfers.decline`, and `transfers.cancel` with these ids. Transfer progress bumps the system revision.

### Draft

`{text, reply_to, attachment_ids, updated_ms}`.

## Reading

### `chat.limits.get`
Args: `{}`. The single set of limits for the composer: `max_text_bytes` (49152), `max_draft_bytes`, `max_attachments` (8), `min_attachment_bytes` (1), `max_attachment_bytes` (8 MiB), `max_attachment_name_bytes`, `max_mime_bytes`, `max_stored_attachments`, `min_expiry_secs` (60), `max_expiry_secs` (30 days), `default_expiry_secs`, `expiry_presets_secs`, `max_idempotency_key_bytes` (128), `max_stored_messages`, `max_custody_messages`, `default_page` (100), `max_page` (500), `max_query_bytes`, `max_events`, `max_bundle_bytes`, `max_bundle_messages`, `remove_files_default` (true), and `transfers` (the `transfers.limits.get` object).

### `chat.conversations.list`
Args: `{query?, include_hidden?}`. Conversations with messages, drafts, or an unblocked contact, newest first. `query` matches labels, names, ids, and message content. Result: `{conversations, unread, cursor}`.

### `chat.conversations.get`
Args: `{conversation_id}`. Result: `{conversation}`. Works for any endpoint, including blocked ones.

### `chat.messages.list`
Args: `{conversation_id?, before?, after?, limit?, query?}`. `before` and `after` are `seq` values. Returns the newest page, or the oldest page after `after`, always in ascending order. Omit `conversation_id` to search everything. Result: `{messages, has_more, cursor}`.

### `chat.messages.get`
Args: `{message_id}`. Result: `{message}`. Error: `message not found`.

### `chat.unread.get`
Args: `{}`. Result: `{unread, conversations: {"<id>": count}}`.

### `chat.events.poll`
Args: `{cursor?, limit?}`. Result: `{events, cursor, reset, more, unread}`. Each event is `{seq, kind, conversation_id, message_id, direction, status}`. Kinds: `message`, `status`, `read`, `deleted`, `blocked`, `draft`, `conversation`.

Without a cursor the call returns the current position and no events. Start from the `cursor` returned by a list call. When `reset` is true, events were lost or the daemon restarted, so reload. Call again while `more` is true. `system.snapshot.chat` is `{unread, cursor}`, and new events bump the system revision. Error: malformed cursor.

### `chat.custody.list`
Args: `{}`. Messages held for other nodes, which never appear in the inbox. Bodies are not exposed. Result: `{relay_enabled, queued, entries: [{id, source, destination, status, envelope, bytes, created_ms, expires_ms}], store_entries, store_bytes, store_max_bytes}`.

## Sending and managing

### `chat.send`
Args: `{conversation_id, text?, reply_to?, attachment_ids?, expires_in_secs?, idempotency_key?, keep_draft?}`.

- `reply_to` is a message id in the same conversation.
- `attachment_ids` come from `transfers.upload` or `transfers.files.list`. Voice and video notes keep their purpose. Attachments need a `direct` conversation.
- `expires_in_secs` overrides the thread setting; 0 means the node default.
- Repeating an `idempotency_key` with the same content returns the original result with `duplicate: true`. The last 256 keys survive restarts.
- Success clears the thread's draft unless `keep_draft` is true.

Result: `{message_id, conversation_id, status, expires_ms, attachments: [{attachment_id, transfer_id, state}], duplicate, message}`.

Errors: unknown or read-only conversation, blocked peer, empty or oversized text, invalid expiry, reply target outside the conversation, missing, removed, empty, duplicate, or too many attachments, reused key with different content, and any `transfers.send` error. A failed send leaves no message and keeps the uploaded files.

### `chat.mark_read`
Args: `{conversation_id?, message_ids?, up_to_seq?}`. Give a conversation, ids, or both. Result: `{marked, unread}`. Read state is saved even if the receipt cannot be queued; receipts to authenticated senders are retried.

### `chat.messages.delete`
Args: `{message_id? , message_ids?, remove_files?}`. Deletes local copies and keeps tombstones so they are not delivered again. `remove_files` defaults to true. Result: `{deleted, message_ids, remove_files, files_released, files}`. `files` is the `transfers.release` result. When `files_released` is false the daemon retries later. Unknown ids are ignored.

### `chat.conversations.delete`
Args: `{conversation_id, remove_files?}`. Deletes every message in the conversation plus its draft and expiry, and hides it until new activity. Same result as `chat.messages.delete`.

### `chat.conversations.open`
Args: `{conversation_id}`. Unhides a deleted conversation. Result: `{conversation}`.

### `chat.draft.get`, `chat.draft.set`, `chat.draft.clear`
`get` and `clear` take `{conversation_id}`. `set` takes `{conversation_id, text?, reply_to?, attachment_ids?}` and replaces the draft. Result: `{conversation_id, draft}`. Errors: oversized text, invalid reply or attachment, draft storage full.

### `chat.expiry.set`
Args: `{conversation_id, expiry_secs}`. Sets how long new messages in this thread may wait for delivery. 0 restores the default. Result: `{conversation_id, expiry_secs}`. Error: value outside the limits.

### `chat.add_contact`
Args: `{conversation_id, petname?}`. Adds the authenticated sender. Result: same as `contacts.add`. Error: the conversation has no authenticated sender.

### `chat.block`
Args: `{conversation_id}`. Blocks the sender's endpoint, or the name for an unverified thread. Result: `{conversation_id, peer, blocked: true}`. Unblock with `policy.unblock`.

## Exchange bundles

Bundles replace manual transmit and ingest. A bundle is an opaque file signed by the exporting node. Messages written by that node arrive authenticated; messages it carries for others arrive in unverified threads. Bundles are not encrypted and do not carry attachment contents.

### `chat.exchange.export`
Args: `{conversation_id?, include_sent?, max_messages?}`. Collects queued messages and receipts, plus relay custody when no conversation is given. `include_sent` adds messages already transmitted but unacknowledged. Exported messages become `transmitted`.

Result: `{messages, forwarded, created_ms, bytes, file_name, mime}` with the file in the response payload. With nothing to export, `messages` and `forwarded` are 0, `file_name` is null, and the payload is empty. Error: no local identity.

### `chat.exchange.last`
Args: `{}`. Returns the most recent export again. Error: none exported.

### `chat.exchange.preview`
Payload: the bundle, or its text in `{bundle}`. Result: `{sender, sender_label, is_contact, is_self, blocked, created_ms, messages, forwarded}`. Errors: missing, oversized, malformed, unsupported, or badly signed bundle.

### `chat.exchange.import`
Same input as preview. Importing twice is harmless. Result: the preview fields plus `{accepted, received, unverified, relayed, rejected, errors}`. Errors: preview errors, a bundle from this node, a blocked sender.

## Legacy RPC changes

- Every message gets a unique id, so identical bodies are kept apart.
- `SendMessage` refuses blocked peers. A legacy contact key that is bound to an endpoint is delivered to that endpoint.
- `ListMessages` omits relay custody and messages hidden by endpoint or legacy name blocks.
- Inbound messages from blocked peers are dropped before storage.
- Direct frames now use a v2 encoding that older nodes cannot read.
