# quantlinks-net-parcel

Durable E0 custody storage backed by `redb`.

- `DurableCustodyStore` stores `CustodyRecord`s keyed by 16-byte message id
  with TTL/priority scheduling (`peek_due`, `dequeue_next`, `ack`, `expire`),
  quota accounting (`Accounting`), and GC/eviction (`gc`) that removes expired
  entries and lowest-priority/oldest entries to satisfy quotas.
- Each mutation uses a single redb write transaction and commit for atomic,
  crash-safe persistence; failed duplicate/sequence/quota checks leave entries
  and the persisted sequence vector unchanged.
- Per-source `SequenceVector`s are validated/persisted on enqueue and can be
  loaded/stored explicitly.
- Sneakernet bundles are stored keyed by 16-byte bundle id with count/byte
  quotas, listing, loading, replacement, and removal.

## Tests

- `tests/phase10_parcel.rs`: record codec malformed rejection, durable queue
  drop/reopen recovery, TTL/priority ordering, sequence vector persistence,
  atomic failure semantics, GC/expiry/eviction accounting, and sneakernet
  bundle storage quotas.
