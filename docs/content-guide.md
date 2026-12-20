# Content, sync, and media guide

This guide covers verified blob transfer, decentralized `p2p://` sites, CRDT
rooms and sync, and voice/video media. All limits listed here are enforced by
the corresponding crates; see [limits.md](limits.md) for the consolidated table.

## Verified blobs and file transfers

- Fixed 16 KiB chunks are grouped into 16-chunk (256 KiB) groups. Outboard hashes,
  bitfields, and Merkle range proofs verify data before use.
- A blob store lifecycle stores `.data`, `.outboard`, and `.bitfield` files under
  the store root named by the blob root hash. Deduplication is by SHA-384 root
  hash.
- `ChunkBitfield` tracks resumable chunk presence with strict padding bits.
  `ResumableDownload` supports a bounded out-of-order window and resumes from
  saved bitfield bytes; multi-peer downloads fail over on unavailable/corrupt
  peer chunks. Requests are chunk-aligned.
- Storage quotas account across all three files, enforce global and per-workload
  quotas, allow pinning by owner, evict unpinned blobs by deterministic logical
  LRU tick, and run GC that reclaims incomplete/orphan triples together.
- Signed compression manifests use ML-DSA-87 and declare codec, version, frame
  size, decompressed size, plaintext Merkle root, optional dictionary hash, and
  frame table. Codecs: `zstd_seekable` (optional dictionary hook), `brotli_text`,
  and `uncompressed`; default frame size 256 KiB; manifest JSON ≤ 1 MiB;
  decompressed size ≤ 256 MiB; plaintext Merkle root is verified after
  decompression.
- `BlobTicket` wraps an attenuated pq-UCAN `BlobRead` invocation bound to the
  session, lease, time confidence, root hash, and byte range.
- `E0RaptorQObject` (legacy API name) provides the shared root-hash interface
  for E0 fountain-profile objects; it is not RFC 6330 RaptorQ.

User workflow: `netctl transfers`, `netctl workloads`, or the UI Transfers
surface show supervised transfer workloads, lifecycle state, and terminal
failure cause. Transfer progress and time-to-complete events update the
Resilience view and Diagnostics metrics. Run `netctl doctor inspect` before
changing host storage if a transfer fails due to quotas or missing files.

## Decentralized web and `p2p://` sites

Sites are resolved locally without DNS from a `did:key` or SHA-384 content
site identifier, using a local cache or injected directory.

- Signed site manifests (`version` 1) bind owner/author, asset list, codec
  metadata, and dynamic table specs; limits are 1 MiB manifest, 4,096 assets,
  256 codecs, and 256 tables. Assets are SHA-384 Merkle verified. Single-file
  compact bundles and E0 parcel plans are available for constrained paths.
- The HTTP/3 gateway (`quantlinks-gateway`, `--gateway-port`, default 9443 UDP)
  and `net-web` gateway core support `GET`, `HEAD`, and byte-range requests for
  full or partial verified assets. The gateway resolves `/p2p/<site>/...` and
  supports the `x-quantlinks-p2p-url` header; requests are validated against
  site manifests and asset ranges.
- Local aliases map friendly names to sites in the alias book; alias provenance
  appears on the Sites surface.
- Dynamic tables are CRDT tables gated by pq-UCAN write policies; owner write
  delegations are issued explicitly.
- Site bundles are capped at 16 MiB (also 16 MiB compressed); E0 plans enforce
  parcel budgets before bulk fetch begins.

User workflow: publish/open sites through the Sites surface, local alias config,
or gateway endpoints. `netctl sites` and `netctl workloads` list site workloads.
Sites require a role with `SiteBackend` (desktop and gateway roles; not
headless-relay or field-relay).

## CRDT sync, rooms, and chat primitives

- Backends: Loro (primary, structured/workspace documents), Automerge (chat log
  documents), and Yrs (wiki/text documents); all implement snapshot, state
  vector, delta exchange, and converge across operation-order shuffles.
- `SyncRoom` integrates documents, a signed append-only event log, a local
  relational projection, binary delta sync, attachment offload handles (using
  the same root hash model as blobs), delivery receipts, and compaction hooks.
- Signed events form an ML-DSA-87 chain over `prev_hash` and sequence; strict
  encoding rejects tampering. Snapshots/compaction produce signed checkpoints.
  E0 log batches wrap signed events with an E0 envelope and optional checkpoint.
- Delivery receipts record monotonic acknowledgements without requiring a
  presence state.

Current alpha boundary: `net-sync` provides the room/log/projection and workload
plumbing exposed through API events and the `sync-room` workload. The shared
control plane reports workload status and event counters; it does not yet
include a full end-user chat composer or room browser. Use the library/API and
workload state for integration work, and check the
[feature catalog](features.md) for status. Attachment/object sizes follow the
limits in [limits.md](limits.md).

## Voice and video media

- **Push-to-talk (PTT):** half-duplex audio controller with channel-busy and
  explicit-over signalling; Opus descriptor/provider is available. Default
  config disables PTT; enabling requires `[media] ptt_enabled = true`.
- **One-way live video:** AV1 and VP9 codec descriptors, frame metadata, and
  scheduler/policy hooks. Configure `media.video_enabled`, `max_video_fps`
  (1–5), and `max_video_bitrate_bps` (100,000–2,000,000).
- **Media frames:** version 1 with a 9-byte header plus 16-byte AES-256-GCM tag
  (25-byte overhead), payload up to 1,200 bytes, per-session ratchet-derived
  keys, and fixed-tag frames (no per-frame signature). The adaptive playout
  buffer uses RTT and jitter estimates; a quality harness records MOS-style
  estimates.
- **Async voice/video notes:** media bundles carry codec id (≤32 bytes),
  language (≤32), transcript text (≤4,096), thumbnail (≤16 KiB), up to 256
  symbols, and ≤256 KiB serialized bundle. E0 parcel plans budget symbols per
  parcel and enforce parcel count/byte limits.
- **Envelope guards:** none of PTT or one-way live video is allowed at E0;
  E0 accepts parcel-budgeted asynchronous media notes. Deep-space mode selects
  async media rather than full-duplex sessions. At lunar RTT (~2.56 s),
  half-duplex PTT is usable while full-duplex conversation is not offered; the
  UI sets expectations rather than claiming otherwise.

User workflow: `netctl media` or the UI Media surface show media workloads and
session state/bitrate/fps events. Media workload runs on desktop roles only;
field-relay/E0 roles reject live media. See
[threat-model.md](threat-model.md) for media expectation caveats and
[networking-guide.md](networking-guide.md) for envelope cutoffs.
