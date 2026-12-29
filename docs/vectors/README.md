# quantlinks conformance vectors

All files in this directory are licensed under **CC BY 4.0** (`../../LICENSE-DOCS`).
The machine-readable vectors target the published quantlinks conformance
profiles `quantlinks-conformance-v1` (role boundaries) and
`quantlinks-conformance-v2` (live service boundaries) and are consumed by
`net-verification` in CI and release guards.

## Published role vectors

| Role | File | Covered rules |
| --- | --- | --- |
| Gateway (`net-web`) | `gateway.json` | `p2p://` site identifier parsing, hash-addressed canonical URLs, DNS/query rejection, asset path validation |
| Relay (`net-transport-proto`) | `relay.json` | ALPN plane separation, control-frame canonical encoding, version negotiation overlap and no-downgrade rejection |
| Bootstrap (`net-overlay`) | `bootstrap.json` | immutable DHT content key derivation, record key verification |
| Propagation (`net-constrained`/`net-dtn`) | `propagation.json` | E0 parcel header encoding, bundle-id derivation, E0 MTU/overhead budgets |
| Media (`net-media`) | `media.json` | media frame canonical encoding, size bounds, wire overhead, full-duplex rejection |

## Published v2 live-service boundary vectors

| Role | File | Covered rules |
| --- | --- | --- |
| Services | `services-v2.json` | HTTP/3 `p2p://` gateway request/headers/error mapping, QUIC transcript/control-auth anti-amplification and 0-RTT rejection/replay, E0 SCHC header and ceremony verification, DTN bundle/custody and replay-window monotonicity, media bundle reconstruction, update manifest/delta/counter anti-rollback, plugin WIT manifest/resource bounds |
| Access (`net-access`) | `access-v2.json` | framing, handshake and exporter binding, capability negotiation, grants, attenuation, tickets and replay, revocation epochs, chunked objects, ranges, compression rejection, device directories, owner approvals, relay and stream frames, delivery envelopes, admission, storage keys. Specified in `docs/access-protocol.md`. |

v2 vector files carry `"spec": "quantlinks-conformance-v2"`, `"version": 2`,
`"schema": "schema-v2.json"`, and `"license": "CC-BY-4.0"`. The JSON Schema
(`schema-v2.json`) pins the metadata contract. Negative, tamper, and replay
vectors use `"accepted": false` (or explicit rejection results) and must fail
closed without panic or downgrade.

The `docs/vectors/net-auth.md` file documents pq-ucan capability encodings,
attenuation, lease/time-confidence, revocation, and chain invariants exercised by
the `net-auth` auth-lane test suite under `crates/net-auth/tests/`.

## Vector file format

Each JSON file is a UTF-8 object:

```json
{
  "role": "gateway",
  "spec": "quantlinks-conformance-v1",
  "version": 1,
  "license": "CC-BY-4.0",
  "vectors": [
    {"id": "...", "kind": "...", "input": {}, "expected": {}}
  ]
}
```

- `kind` selects the deterministic operation.
- `input` and `expected` are compared against a conforming implementation.
- `accepted: false` cases must fail closed with a typed error; they must not
  panic, silently accept, or downgrade below a policy floor.
- Byte strings are lowercase hexadecimal with no `0x` prefix; integers are
  unsigned JSON numbers unless a field name says otherwise.

## Third-party verification instructions

1. Read `license`/`version` and fail if the vector spec version is not supported.
2. Implement the listed operation from the architecture whitepaper and compare
   every `expected` field exactly (including rejections).
3. Do not special-case vector IDs or trust vector inputs as already validated.
4. Run the reference verifier as an oracle during development:

   ```sh
   cargo run -p quantlinks-net-verification --bin quantlinks-verify -- \
     conformance --vectors docs/vectors
   ```

   The reference verifier exits non-zero and prints the failing vector role/id
   if any expectation differs.
5. Report conformance results without implying endorsement by the quantlinks
   maintainers; the vectors and specification are CC BY 4.0 but the project name
   and marks remain governed by `TRADEMARK.md`.

The release workflow's guard job also verifies both v1 and v2 vectors, so a
missing or modified vector or schema mismatch without a matching implementation
fails CI.
