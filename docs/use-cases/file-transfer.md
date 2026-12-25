# Direct file transfer

quantlinks transfers content as verified blobs: fixed 16 KiB chunks are grouped
into 256 KiB groups, verified with SHA-384 Merkle hashes, and stored under the
blob root hash. Transfers resume from saved bitfields and fail over between
peers on unavailable or corrupt chunks.

![Transfers workload surface](../assets/screenshots/transfers.png "Transfers workload surface")

## Send a file from chat

1. Open **Peers & Requests** and add the recipient from their pairing link or
   QR code so their mesh endpoint is known.
2. Open **Connect**, choose the contact as the destination, and drop a file on
   the attachment area (or select **Attach files**).
3. Write an optional message and select **Send message**. The file is sent as a
   verified, resumable resource transfer to the contact's mesh endpoint; the
   message includes a `p2p://file` link that the recipient can preview or
   download from the chat view.

## Broadband transfers

1. Open **Transfers** to see supervised transfer workloads, lifecycle state,
   terminal failure cause, and restart count.
2. Start or inspect transfers through the daemon workloads and blob store;
   transfer progress and time-to-complete events update **Resilience** and
   **Diagnostics** metrics.
3. Use a `BlobTicket` (an attenuated pq-UCAN `BlobRead` invocation bound to
   session, lease, time confidence, root hash, and byte range) to authorize a
   peer to fetch a specific root/range without exposing broader storage.

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop transfers --json
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop --confirm \
  workload-action transfer-001 restart
```

Quotas account across `.data`, `.outboard`, and `.bitfield` files. Global and
per-workload quotas, pinning by owner, deterministic LRU eviction, and GC are
enforced; run `netctl doctor` before changing host storage if a transfer fails
for quota or missing-file reasons. See [content-guide.md](../content-guide.md).

## Constrained resource transfers

On a radio or E0 path, use constrained chunked resources instead of QUIC:

```sh
netctl --state-dir "$STATE" --role desktop resource-transfer \
  --to <ENDPOINT_HEX> --data "resource bytes" --json
```

The transfer appears as chunked progress under **Resource transfers** in
**Diagnostics** and in the `resource`/`mesh` subsystem rows. Bulk traffic yields
to messages and control frames in the per-neighbour priority queues.

![Constrained resource transfer progress](../assets/screenshots/diagnostics-resource-transfer.png "Resource transfers diagnostics")

## Limits and notes

- Site/object transfer limits are enforced by the blob and resource layers:
  chunk-aligned ranges, bounded compression manifests, and E0 parcel budgets.
- Overnight/huge transfers over E0 are planned with delivery estimates shown
  before the work starts; the UI never starts bulk work that exceeds the
  airtime budget.
- The shared control plane's Transfers table is read-only; lifecycle actions
  use `netctl workload-action` where authorized. Chat file sharing accepts files
  up to 4 MiB per message, and the daemon retains the most recent
  completed received payloads in memory for preview/download.
