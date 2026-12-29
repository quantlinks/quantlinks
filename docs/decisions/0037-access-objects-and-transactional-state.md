# 0037 — Chunked access objects and transactional state

- **Status:** proposed
- **Date:** 2026-12-28
- **Deciders:** maintainers / owner

## Context

Pre-release access objects were JSON documents of number arrays. A reader
could not verify a range without the whole object, and sending was bounded by
the 1 MiB control frame. Durable state, including every object, lived in one
signed JSON file whose 128 MiB limit sat below the 512 MiB object quota.
Daemon configuration changes and their idempotency records were written
separately.

## Decision

- An object is a binary container: magic `QLO2`, two big-endian lengths, a
  canonical JSON body, an ML-DSA-87 signature over `domain || body`, and
  256 KiB AES-256-GCM chunks. The body commits to one SHA-384 digest per
  chunk. Service deliveries use the same layout under `QLS2`.
- Protocol version 2 negotiates optional capabilities inside the signed
  handshake. Uploads stream over a write ticket on the data channel.
- `AccessStore` is one atomic record set, backed by redb. Object containers
  are staged, re-read, verified, and synced before the commit that indexes
  them. The service key signs a digest of the full record set.
- Each mutation runs under the service lock and is committed before its
  result is returned. A failed mutation or commit restores prior state.
- Changes to daemon configuration write an intent record first. On restart
  the intent is compared with the restored configuration generation and
  fields, and the idempotency record is completed when the change took effect.
- Garbage collection runs periodically and skips objects held by a ticket or
  a live read.

## Consequences

### Positive

Readers seek and resume with per-chunk verification. Storage is bounded only
by its quota. Acknowledged writes survive a process crash as one unit.

### Negative / costs

Version 1 objects were signed by their senders and cannot be converted. The
one-time migration keeps grants, revocations, directories, and service keys
and leaves the old state file beside the store. Partial uploads are held in
memory and are lost on a daemon restart.

## Alternatives considered

Keeping objects inside the database would copy large media through redb.
Writing the operation record after the side effect was rejected because a
retry after a crash could not find its outcome.
