# quantlinks-net-blobs

SHA-384 Merkle verified streaming, resumable multi-peer downloads, on-disk blob
lifecycle, compression manifests, authorized ephemeral blob tickets, and E0
fountain-profile (non-RFC-6330) compatibility.

## Layout and verification

- Fixed 16 KiB chunks grouped into 16-chunk groups (256 KiB).
- `.data`, `.outboard`, `.bitfield` files live under the store root named by
  the blob root hash.
- Outboards encode the magic/version/params/length/root and chunk hashes;
  decoding recomputes group/root hashes and rejects tampering or root mismatch.
- Range proofs cover only the touched chunk groups: all chunk hashes of touched
  groups (boundary padding is bounded to at most two partial groups) plus binary
  group-tree inclusion paths. Requests are chunk-aligned; local reads offer a
  zero-copy verified slice.
- `ChunkBitfield` tracks resumable 16 KiB chunk presence with strict padding-bit
  validation; `ResumableDownload` supports a bounded out-of-order window and
  resumes from saved bitfield bytes. `download_from_peers` fails over on
  unavailable or corrupt peer chunks.

## Storage lifecycle

`BlobStore` deduplicates by root hash, enforces global and per-workload quotas,
pins by owner, evicts unpinned blobs by deterministic logical LRU tick, accounts
on-disk bytes across all three files, explains storage rows, and runs GC that
reclaims incomplete/orphan triples together so `.outboard`/`.bitfield` can never
be orphaned.

## Compression manifests

`CompressionManifest` is signed with ML-DSA-87 and declares codec,
codec_version, frame_size, decompressed_size, plaintext Merkle root, optional
dictionary hash, and frame table. `zstd_seekable` frames support optional
dictionary hooks and random frame reads; `brotli_text` covers text bundles;
`uncompressed` is the identity codec. Decoder limits and frame bounds fail
closed, and the plaintext Merkle root is verified after decompression.

## Tickets and E0 compatibility

`BlobTicket` wraps an attenuated pq-ucan `BlobRead` invocation binding signed by
the workload, verifies lease/time confidence/session binding, and enforces the
root hash and byte-range containment. `E0RaptorQObject` (legacy API name) provides the shared root-hash
compatibility interface for E0 fountain-profile objects (see ADR 0014; not
RFC 6330 RaptorQ).

## Tests

- `tests/phase7_blobs.rs`: Merkle streaming/proof tamper tests, bitfield
  transitions, exact 16 KiB resume and multi-peer failover, store quota/LRU/pin/
  GC/accounting, compression manifest/dictionary/limit/tamper tests, ticket
  attenuation/time/range tests, and E0 compatibility.
- `tests/fuzz_smoke.rs` + `fuzz/fuzz_targets/{decode_blob_manifest,decode_merkle_proof,decompress_blob}.rs`.
- `kani/bitfield.rs`: Kani proofs for partial bitfield transitions.
