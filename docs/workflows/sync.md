# Sync folders

The `sync` workflow feature shares a folder of documents between nodes. Call
its operations through `WorkflowCall` or `netctl workflow sync.<op> --args JSON`.

## Model

- The node that creates a folder is its owner. The owner issues invites,
  removes members, sets the conflict policy, and deletes the folder.
- Every member can read, write, and delete documents. Members exchange
  documents through the owner, so each member needs a link to the owner.
  Edits made while the owner is unreachable are delivered when the link
  returns.
- Documents are accepted only from current members. Nodes compare state when
  a link comes up, after each change, and every 15 seconds.
- A folder stores documents either in daemon storage (`storage: "managed"`)
  or in a directory the user chose (`storage: "directory"`). Bound
  directories are rescanned every 2 seconds.
- The feature exists only on roles with the site backend (desktop).

`folder` arguments accept either the local `id` (`sync-N`, the same id the
workspace API uses) or the `shared_id`.

## Conflicts

Each revision carries a version vector. Two edits of one path that did not
see each other conflict. Identical content never conflicts. The policy is
shared by the whole folder and applied by the owner:

| Policy | Result |
| --- | --- |
| `prompt` (default) | Both versions are held until someone resolves the conflict. |
| `prefer-local` | The version the owner holds wins. |
| `prefer-remote` | The concurrent version arriving from a member wins. |

While a conflict is open each node keeps showing its own version. Any member
can resolve it. `local` and `remote` are always relative to the calling node.
`both` keeps one version at the path and saves the other as
`name (conflict xxxxxxxx).ext`; the owner's version stays at the path. If one
side is a deletion, `both` keeps the surviving version.

## Shapes

Folder summary:

```json
{
  "id": "sync-1", "shared_id": "32 hex", "name": "Team", "owner": "endpoint",
  "role": "owner | member", "state": "active | removed | closed | blocked",
  "conflict_policy": "prompt", "storage": "managed | directory",
  "local_path": "", "member_count": 2, "document_count": 3,
  "total_bytes": 120, "conflict_count": 0, "created_ms": 0,
  "last_synced_ms": 0, "error": ""
}
```

`removed` means the owner removed this node, `closed` means the owner deleted
the folder, and `blocked` means this user blocked the owner. In those states
the local copy stays readable and can be deleted. `error` holds the latest
problem, such as a missing directory or a full folder.

Folder detail adds:

```json
{
  "members": [{ "peer": "", "role": "owner | member", "joined_ms": 0, "online": true, "blocked": false }],
  "invites": [{ "id": "", "peer": "", "created_ms": 0, "expires_ms": 0, "uses_left": 1 }],
  "skipped": [{ "path": "", "reason": "" }]
}
```

Document: `{ path, revision, author, size, digest, deleted, modified_ms }`.

Join: `{ id, shared_id, owner, state, reason, created_ms, expires_ms }`.
`state` is `pending`, `joined`, `refused`, or `expired`. `reason` is
`invalid` (unknown, used, or revoked), `expired`, `full`, `blocked`, or
`unavailable`.

Limits: `{ max_document_bytes, max_documents, max_folder_bytes,
max_path_bytes, max_members, max_invites, default_invite_ttl_ms,
min_invite_ttl_ms, max_invite_ttl_ms, conflict_policies }`.

`system.snapshot` includes `sync: { folders: [summary], joins: [join],
conflict_count }`.

## Operations

Only `document.write`, `document.read`, and `conflict.read` use the payload.

### Folders

| Operation | Args | Result |
| --- | --- | --- |
| `sync.status` | `{}` | `{ available, reason?, limits }` |
| `sync.list` | `{}` | `{ folders: [summary], joins: [join], limits }` |
| `sync.get` | `{ folder }` | detail |
| `sync.create` | `{ name, local_path?, conflict_policy? }` | detail |
| `sync.bind` | `{ folder, local_path }` | detail. Attaches a directory to a managed folder. |
| `sync.set_policy` | `{ folder, conflict_policy }` | detail. Owner only. An automatic policy settles open conflicts. |
| `sync.rescan` | `{ folder }` | detail. Rescans disk and contacts peers now. |
| `sync.leave` | `{ folder }` | `{ deleted: true }`. Members only. |
| `sync.delete` | `{ folder }` | `{ deleted: true }`. The owner closes the folder for everyone; a member leaves. |
| `sync.remove_member` | `{ folder, peer }` | detail. Owner only. |

Leaving or deleting never removes files from a bound directory.

`local_path` must be an existing absolute directory owned by the user running
the node. Home and root directories, system locations, hidden directories,
daemon state, and directories overlapping another sync folder are refused.

### Invites

| Operation | Args | Result |
| --- | --- | --- |
| `sync.invite` | `{ folder, peer?, ttl_ms?, max_uses? }` | `{ id, peer, created_ms, expires_ms, uses_left, link? }` |
| `sync.revoke_invite` | `{ folder, invite }` | `{ revoked: true }` |
| `sync.invite.preview` | `{ link }` | `{ owner, shared_id, expires_ms, expired, online, contact, blocked, joined }` |
| `sync.join` | `{ link }` or `{ request }`, plus optional `local_path` | join |
| `sync.cancel_join` | `{ join }` | `{ cancelled: true }` |

- Without `peer`, the result has a bearer `link` of the form
  `p2p://sync/<owner>/<shared_id>/<token>?expires=<ms>`. The link is returned
  once; the owner keeps only a digest.
- With `peer`, the invite is delivered to that node as a `sync_invite`
  request and only that node can redeem it. No link is returned.
- `ttl_ms` defaults to 24 hours and ranges from 1 second to 30 days.
  `max_uses` defaults to 1 and can be up to 16 for bearer links.
- Joining is asynchronous. Watch `joins` in `sync.list` or the snapshot. If
  the owner is offline the request waits until the invite expires.
- `request` is the id of a pending `sync_invite`, for joining with a
  `local_path`. Plain `requests.accept` joins with managed storage.
- `sync.cancel_join` also dismisses a finished join record.

### Documents

| Operation | Args | Result |
| --- | --- | --- |
| `sync.document.list` | `{ folder }` | `{ documents: [document + conflicted] }` |
| `sync.document.read` | `{ folder, path }` | document, plus `text` for UTF-8 up to 256 KiB. Bytes in the payload. |
| `sync.document.write` | `{ folder, path, text?, base? }` | document. Content in `text` or the payload. |
| `sync.document.delete` | `{ folder, path, base? }` | `{ deleted: true }` |

`base` is the `revision` the edit started from, or `""` to require that the
document does not exist. A mismatch fails with "the document changed since it
was read".

Paths are relative and `/`-separated, at most 240 bytes and 8 levels. Hidden
names, `..`, control and bidirectional characters, `\ : * ? " < > |`, Windows
device names, and shortcut file types are refused. Paths that differ only by
case, or that use one name as both file and directory, collide.

### Conflicts

| Operation | Args | Result |
| --- | --- | --- |
| `sync.conflict.list` | `{ folder? }` | `{ conflicts, history }` |
| `sync.conflict.read` | `{ conflict, side: "local" \| "remote" }` | Same as `document.read`. |
| `sync.conflict.resolve` | `{ conflict, resolution: "local" \| "remote" \| "both" }` | See below. |

A conflict is `{ id, folder, folder_name, path, created_ms, local: document,
remote: document }`. A history entry is `{ id, folder, path, resolution,
automatic, kept_author, dropped_author, copy_path, resolved_ms }`, where
`resolution` is from the owner's side or `superseded`.

On the owner, resolving returns the history entry with `state: "resolved"`.
On a member it returns `{ id, folder, state: "requested" }` and needs the
owner online. The owner ignores the request if either version has changed.

## Requests and notices

| Kind | Type | Detail |
| --- | --- | --- |
| `sync_invite` | request | `{ shared_id, invite, name, conflict_policy, expires_ms }` |
| `sync_joined` | notice to owner | `{ folder, shared_id, name }` |
| `sync_left` | notice to owner | same |
| `sync_removed` | notice to member | same |

At most 4 pending invites per sender and 32 overall are kept.

## Blocks

- An owner who blocks a member removes that member and revokes invites
  addressed to them.
- A member who blocks the owner detaches the folder (`blocked`).
- A member ignores documents authored by another member it has blocked.
- Pending joins and invites from a blocked identity are dropped.

## Limits

1 MiB per document, 512 documents and 64 MiB per folder, 512 MiB across
folders, 64 folders, 16 members besides the owner, 16 open invites, and 32
open conflicts per folder.

## Errors

- Invalid arguments, paths, links, or limits; expired invite; already a
  member; too many invites, members, or documents; storage limit.
- "only the folder owner can do this".
- "this node is no longer a member of the folder".
- "this identity is blocked".
- "delete the old copy of this folder before joining again".
- Unknown folder, document, invite, member, or conflict.

## Workspace API

Workspace sync folder records and these folders are the same set. Records
created with `sync_add` use managed storage; their stored path is not opened
until `sync.bind`. The record's `invite_code` grants nothing, so clients
should use `sync.invite`. `sync_delete` behaves like `sync.delete`. Conflicts
appear in the workspace list, and `sync_conflict_resolve` accepts `local`,
`remote`, `both`, `prefer-local`, or `prefer-remote`; any other label keeps
the local version. Text written through `SyncFolderExchange` is shared as a
document named by its `document_id`.
