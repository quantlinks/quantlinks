# 0005 — Content Merkle layout, compression manifests, and CRDT backends

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The content and sync layers provide content-addressed verified streaming and CRDT synchronization.
Blob formats need bounded proof overhead, resumable 16 KiB chunk downloads,
and tamper-evident storage sidecars. Compression needs signed manifests with
strict decoder limits, and sync needs a primary CRDT backend plus adapters for
existing document formats.

## Decision

- `net-blobs` uses fixed 16 KiB chunks grouped into 16-chunk (256 KiB) groups.
  Outboards store chunk hashes; range proofs include all chunk hashes for
  touched groups (bounding partial boundary padding to two chunk groups) and
  binary group-tree inclusion paths. SHA-384 is computed through `net-crypto`.
- On-disk blobs use coordinated `.data`, `.outboard`, and `.bitfield` files.
  Deduplication, pin-exempt LRU eviction, global/per-workload quotas, disk
  accounting, and GC operate on the full triple so sidecars are never orphaned.
- Compression manifests are ML-DSA-87-signed JSON with strict unknown-field
  rejection, codec/version/frame-size/limit/dictionary-hash declarations, zstd
  seekable frames with optional dictionary hooks, brotli for text bundles, and
  plaintext Merkle verification after bounded decompression.
- `net-sync` uses Loro (Fugue/DAG) as the primary CRDT backend, with Automerge
  and Yrs adapters selected per document type through a common binary delta
  trait. Signed append-only logs, deterministic relational projection, E0
  batched envelopes with ML-DSA-87 checkpoints, attachment handles referencing
  `net-blobs` roots, and monotonic delivery receipts are provided by the crate.
- The workspace `deny.toml` explicitly documents duplicate-version skips
  introduced by Loro/automerge/yrs transitive graphs; `cargo-deny` remains the
  dependency authority and no banned crypto/provider crate is introduced.

## Consequences

- Range proof overhead is bounded by requested chunks plus at most two partial
  boundary chunk groups and logarithmic group-tree paths.
- Fuzz targets cover manifest, compression payload, and Merkle proof decoders;
  a Kani harness covers partial bitfield transitions.
- Upgrading Loro/Automerge/Yrs requires re-running convergence property tests
  and `cargo-deny`.
