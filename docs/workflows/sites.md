# Sites, shares, and links

The `sites`, `shares`, and `links` workflow features publish signed sites,
serve capability share links, and resolve `p2p://` links. Call them through
`WorkflowCall` or `netctl workflow <op> --args JSON`. They exist only on the
desktop role. The design is recorded in
[decision 0046](../decisions/0046-site-publication-and-preview-isolation.md).

These features create no incoming requests.

## Conventions

- Times are Unix milliseconds. Peers are 32-character endpoint ids.
- Operations ending in `list` or `get` are read-only. All others need the
  config scope and an idempotency key. Use a fresh key for each fetch.
- `id` arguments of `sites.*` accept a 64-character site id or a
  `p2p://site/<id>/` address.
- Operations that may contact a peer accept an optional `timeout_ms`
  (default 15000, clamped to 200..60000). At most two local calls wait on
  peers at once; further calls fail with `busy`.
- `links.*` reports failures inside the result. `sites.*` and `shares.*`
  fail the call, and the error text contains `[code]`.

### Error codes

| Code | Meaning |
| --- | --- |
| `invalid_request` | An argument is missing or malformed. |
| `invalid_link` | The text is not a well-formed link. |
| `unsupported_link` | The link kind is not handled. |
| `invalid_path` | A local path or site path was rejected, including symlinks. |
| `too_large` | A size or count limit was exceeded. |
| `denied` | The path is daemon state, or the target is refused. |
| `not_found` | Absent, or not visible to this node. The two look the same. |
| `asset_not_found` | The site exists but has no such file. |
| `unpublished` | The publisher withdrew the site. |
| `expired` | The share link or preview expired. |
| `revoked` | The publisher revoked the share link. |
| `legacy_not_found` | A `share-N` link that this node did not create. |
| `content_unavailable` | A legacy share's target cannot be read. |
| `blocked` | This node blocks the publisher. |
| `peer_offline` | The publisher is not connected. |
| `peer_unsupported` | The publisher runs an older version. |
| `paused` | Networking is paused or stopped. |
| `timeout` | The publisher did not answer in time. |
| `busy` | Too many fetches. Retry shortly. |
| `stale` | The site changed during the fetch. |
| `verification_failed` | A signature, digest, or response was invalid. |
| `rollback` | The publisher offered an older or conflicting revision. |
| `unavailable` | The node or publisher cannot serve the request. |
| `internal` | Local storage or another internal failure. |

## Shapes

`Site`:

```json
{
  "id": "<64 hex>", "address": "p2p://site/<id>/", "publisher": "<endpoint>",
  "title": "Notes", "description": "", "entry": "/index.html",
  "sequence": 3, "published_ms": 0, "asset_count": 12, "total_bytes": 40960,
  "local": false
}
```

A hosted site (`local: true`) also has `visibility`
(`public` | `contacts` | `selected`), `selected` (endpoint array), `source`
(local directory), and `created_ms`. Where noted, `assets` is an array of
`{path, size, mime}`.

`Preview`:

```json
{
  "preview_id": "<32 hex>", "site_id": "<id>", "sequence": 3,
  "origin": "http://<random>.preview.localhost:51234",
  "url": "http://<random>.preview.localhost:51234/", "path": "/index.html",
  "sandbox": "", "expires_ms": 0
}
```

`Share` (owner view):

```json
{
  "id": "<32 hex>", "link": "p2p://share/<endpoint>/<token>",
  "name": "a.pdf", "label": "a.pdf", "mime": "application/pdf", "size": 100,
  "created_ms": 0, "expires_ms": 0, "recipients": [], "state": "active"
}
```

`state` is `active`, `expired`, or `revoked`. `link` is `null` unless active.
`expires_ms` 0 means no expiry.

`SharedContent`: `{publisher, local, legacy, name, label, mime, size, digest,
expires_ms}`. Legacy shares add `legacy_id` and `legacy_kind`
(`file` | `site`). `digest` is SHA-384 hex. The bytes are in the payload.

## Sites

Publishing copies a directory into daemon storage. Limits: 32 sites, 512
files and 64 MiB per site, 8 MiB per file, 512 MiB in total, 512-byte paths,
16 levels. Hidden files and directories are skipped. Symlinks, special files,
and anything inside or containing daemon state are rejected.

Visibility is enforced by the publisher for listings and fetches. The default
is `contacts`. Only `public` sites appear in the shared service catalog.

| Operation | Args | Result |
| --- | --- | --- |
| `sites.list` | `{}` | `{sites: [Site], limits: {max_sites, max_files, max_file_bytes, max_site_bytes, max_selected}}` |
| `sites.get` | `{id}` | `Site`, with `assets` when known. No network access. |
| `sites.pick_directory` | `{}` | `{path: string \| null}` from the daemon host's native directory chooser |
| `sites.publish` | `{path, title?, description?, entry?, visibility?, selected?}` | `Site` + `skipped_hidden` |
| `sites.republish` | `{id, path?, title?, description?, entry?, visibility?, selected?}` | `Site` + `skipped_hidden` |
| `sites.set_visibility` | `{id, visibility, selected?}` | `Site` |
| `sites.unpublish` | `{id}` | `{id, unpublished: true}` |
| `sites.audience.list` | `{id?}` | `{people: [{peer, name, contact, verified, selected, online}]}` |
| `sites.publishers.list` | `{}` | `{peers: [<endpoint>]}` of publishers with a locally known listing |
| `sites.peer.list` | `{peer}` | `PeerSites` |
| `sites.peer.refresh` | `{peer, timeout_ms?}` | `PeerSites` |
| `sites.open` | `{id, timeout_ms?}` | `Site` + `assets` |
| `sites.fetch` | `{id, path?, timeout_ms?}` | `{site, path, mime, size}` + payload |
| `sites.preview_open` | `{id, path?, timeout_ms?}` | `Preview` |
| `sites.preview_extend` | `{preview_id}` | `Preview` without `url` and `path` |
| `sites.preview_close` | `{preview_id}` | `{closed}` |

- `sites.pick_directory` opens the native folder chooser on the daemon host
  (macOS, Windows, or Linux with zenity/kdialog/yad) and returns `null` when
  cancelled. Headless hosts report `unavailable`; callers can still supply a
  path directly.
- `path` for publishing is an absolute or `~/` home-relative local directory. `title` (128 bytes)
  defaults to the directory name. `description` holds 512 bytes. `entry`
  defaults to `/index.html`, `/index.htm`, the first HTML file, or the first
  file.
- `sites.republish` rereads `source` unless `path` is given and keeps the id.
  It keeps the previous entry while that file exists.
- `selected` holds up to 256 endpoints and is used only with
  `visibility: "selected"`. `sites.audience.list` feeds the people picker.
- Every change increments `sequence` and closes local previews of that site.
- `sites.open` and `sites.fetch` ask the publisher for the current revision
  each time. An empty or `/` path selects the entry.

`PeerSites` is `{peer, online, blocked, loaded, updated_ms, sites: [Site],
rejected: [id]}`. The daemon refreshes it when a peer connects, when the
publisher reports a change, and every minute, so `sites.peer.list` is enough
for contact details. `rejected` lists sites dropped for rollback or limits.

### Preview

Render `<iframe src={url} sandbox={sandbox} referrerpolicy="no-referrer">`.
The app CSP allows frames only from `http://*.preview.localhost:*`. Previews
show static content: scripts, forms, and outside requests are disabled. A
preview lasts 10 minutes, can be extended up to one hour in total, and
opening a fifth closes the oldest. The daemon also closes it when the site is
withdrawn, access is lost, the publisher is blocked, or networking stops. The
preview listener is on the daemon's host, so the client must run there.

## Shares

| Operation | Args | Result |
| --- | --- | --- |
| `shares.list` | `{}` | `{shares: [Share], limits: {max_shares, max_bytes, default_ttl_ms, max_ttl_ms}}` |
| `shares.create` | `{path?, name?, label?, mime?, ttl_ms?, recipients?}` | `Share` |
| `shares.revoke` | `{id}` | `Share` |
| `shares.remove` | `{id}` | `{removed}` |
| `shares.fetch` | `{link, timeout_ms?}` | `SharedContent` + payload |

- `shares.create` takes either an absolute local `path` or the bytes in the
  payload with `name`. The content is copied at creation. Limit 16 MiB per
  share, 128 active shares, 256 MiB in total.
- `ttl_ms` defaults to 7 days, allows up to 365 days, and 0 means no expiry.
- Anyone holding the link can fetch it unless `recipients` (up to 64
  endpoints) is set.
- `shares.revoke` keeps a record so later fetches report `revoked`.
  `shares.remove` deletes the record, after which fetches report `not_found`.
- `shares.list` includes live links, newest first.

## Links

### `links.open`

Args `{link, preview?, timeout_ms?}`. The call succeeds whenever the daemon
handles it.

Failure: `{ok: false, kind, error: {code, message}}`, where `kind` is `site`,
`share`, `contact`, `sync`, or `unknown`.

Success has `ok: true`, `kind`, and the normalized `link`, plus:

| kind | Fields |
| --- | --- |
| `site` | `id`, `publisher`, `path`, `site`, `mime`, `size`, and the file in the payload |
| `site` with `preview: true` | `id`, `publisher`, `path`, `site` (with `assets`), `preview` (`Preview`) |
| `share` | `publisher` (absent for legacy), `legacy`, `legacy_id?`, `share` (`SharedContent`), and the payload |
| `contact` | `contact`, the result of `contacts.link.preview`, or `null` if unavailable. Add with `contacts.add`. |
| `sync` | `invite`, the result of `sync.invite.preview`. Join with `sync.join`. |

Legacy `p2p://share/share-N` links resolve only against this node's records.

### `links.get`

Args `{link}`. Parses without network access and returns `{ok: true, kind,
link, ...}` with the identifying fields above, or the failure shape.

### `links.list`

Args `{text}`. Returns `{links: [{start, end, kind, link, ...}]}` for up to 32
supported links in the first 64 KiB. `start` and `end` are UTF-16 offsets, so
`text.slice(start, end)` is the link text.

## Snapshot

`system.snapshot` carries `sites: {hosted, known_remote, previews}` and
`shares: {active}`.

## Desktop deep links

The Tauri shell queues up to 8 `p2p://` links, including the one that
launched the app, and passes each to `window.quantlinksHandleDeepLink(url)`
once that function exists. Define it when the renderer is ready to call
`links.open`.
