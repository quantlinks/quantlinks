# quantlinks-net-sync

CRDT synchronization backend adapters, signed append-only room logs, local
relational projections, binary delta sync, snapshots/compaction hooks, E0
batched log envelopes with ML-DSA-87 checkpoints, attachment offload handles,
and delivery receipt state.

## CRDT backends

`CrdtBackend` exposes text operations, snapshots/import, state vectors, binary
deltas, and text reads. The dynamic `Backend` wrapper provides:

- **Loro** as the primary backend (Fugue/DAG history; structured/workspace
  documents by default).
- **Automerge** adapter (chat log document type by default), sharing a common
  base snapshot with deterministic actor IDs.
- **Yrs** adapter (wiki/text page document type by default).

All backends implement snapshot/state-vector/delta exchange and converge across
deterministic operation-order shuffles.

## Rooms, logs, and projection

- `EventLog` stores ML-DSA-87-signed append-only events chained by `prev_hash,
  seq` with canonical binary encoding and strict decode/verify.
- `RelationalProjection` replays signed events into deterministic event,
  document, and attachment rows with a reproducible state root; attachment
  handles carry the same root hash used by `net-blobs`.
- `SyncRoom` integrates documents, log, projection, binary `DeltaMessage`
  sync, attachment events, delivery receipt state (monotonic acknowledgements
  without a presence requirement), and compaction hooks.
- `SnapshotPolicy`/`CompactionPolicy` produce `DocumentSnapshot`s and an
  ML-DSA-87 `SignedCheckpoint`; `E0LogBatch` wraps signed log events with an E0
  envelope and optional checkpoint.

## Tests

`tests/phase7_sync.rs` covers CRDT convergence property tests across all three
backends and operation shuffles, chain/signature tamper tests, deterministic
projection and attachment offload, binary delta sync, snapshot/compaction and
restore, E0 batch/checkpoint signatures, and receipt monotonicity.
