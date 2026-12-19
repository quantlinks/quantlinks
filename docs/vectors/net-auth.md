# net-auth conformance vectors

Licensed under CC BY 4.0. These vectors describe the deterministic rules and
canonical encodings exercised by the `net-auth` auth-lane test suite.

## Canonical capability encodings

`Capability::encode` emits a one-byte tag, then canonical fields.

| Capability | Encoding |
| --- | --- |
| `MsgSend { room: "lobby" }` | `01 00000005 6c6f626279` |
| `AdminSession { scope: "session:*" }` | `09 00000009 73657373696f6e3a2a` |
| `BlobRead { root_hash: [0x11; 48], offset: 100, length: Some(500) }` | `06 00000030` + 48 bytes of `11` + `0000000000000064 01 00000000000001f4` |
| `VpnForward { prefix: "2001:db8::/32" }` | `05 0000000c 323030313a6462383a3a2f3332` |

Strings and byte fields are length-prefixed with a big-endian `u32`; optionals
use a one-byte presence flag.

## Attenuation vectors

| Parent | Child | Expected |
| --- | --- | --- |
| `BlobRead root R, [0,1000)` | `BlobRead root R, [100,600)` | accept |
| `BlobRead root R, [100,600)` | `BlobRead root R, [99,600)` | reject `CapabilityExpansion` |
| `BlobRead root R, [100,600)` | `BlobRead root R, [100,601)` | reject `CapabilityExpansion` |
| `BlobRead root R, [0,∞)` | `BlobRead root R, [5,6)` | accept |
| `MediaReceive room=lobby` | `MediaSend room=lobby` | reject `CapabilityExpansion` |
| `VpnForward 2001:db8::/32` | `VpnForward 2001:db8:1::/48` | accept |
| `VpnForward 2001:db8:1::/48` | `VpnForward 2001:db8::/32` | reject `CapabilityExpansion` |
| `SiteWrite /docs/` | `SiteWrite /docs/guide/` | accept |
| `SiteWrite /docs/guide/` | `SiteWrite /docs/` | reject `CapabilityExpansion` |
| `PluginInvoke p chat/*` | `PluginInvoke p chat/room1` | accept |
| `AdminSession session:*` | `AdminSession session:read` | accept |

## Lease and time-confidence vectors

Lease `[100, 200]`:

- `TimeConfidence(150, ±0)` → valid.
- `TimeConfidence(150, ±60)` → reject `InsufficientTimeConfidence`.
- `TimeConfidence(250, ±0)` → reject `TokenExpired`.
- `TimeConfidence(50, ±0)` → reject `TokenNotYetValid`.
- `TimeConfidence(110, ±20)` → reject `InsufficientTimeConfidence`.

## Revocation vectors

- Bundle epoch 1, issued_at 900, revokes leaf token ID → applied by
  `RevocationState`; chain verification rejects with `Revoked`.
- Replaying epoch 1 or applying epoch 1 again → reject `RevocationReplay`.
- Bundle epoch 2 with empty revocation list → accepted; epoch becomes 2.
- Bundle issued_at 2000 evaluated at now 1000 ±10 → reject
  `RevocationLeaseInvalid`.
- Bundle issued_at 10 evaluated at now `MAX_REVOCATION_BUNDLE_AGE_SECS + 1000`
  → reject `RevocationLeaseInvalid`.
- Bundle signed by a different issuer than the trusted revocation authority →
  reject `UntrustedRevocationIssuer`.

## Chain-verification invariants

- Empty chain → `EmptyChain`; chain longer than 8 tokens → `ChainTooDeep`.
- Root issuer must equal subject; child `parent` must equal previous token ID;
  child issuer must equal previous audience; subject must not change.
- Child leases and capability sets must be subsets of the parent.
- Any revoked token ID in the chain → `Revoked`.
