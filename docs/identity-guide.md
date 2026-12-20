# Identity, custody, and capabilities

quantlinks uses one post-quantum identity and authorization substrate across
networks, roles, transports, plugins, and releases. This guide explains
`did:key` principals, key custody, suite/identity lifecycle, pq-UCAN
capabilities, and admin sessions.

## Principals and cryptography

- Principals are `did:key` identifiers encoding an ML-DSA-87 verification key
  with multicodec `0x1212` and base58btc. Suite v1 is strict CNSA 2.0:
  ML-KEM-1024, ML-DSA-87, AES-256-GCM, SHA-384/SHA-512, HKDF-SHA384. There is
  no classical-only wire fallback.
- `ShortHandle` is an 8-byte SHA-384 prefix of the stable root key for compact
  references and survives per-suite key migration.
- Suite lifecycle states are `Active`, `Deprecated`, `Disabled`, and `Removed`,
  with a default 24-month overlap window. `select_at` rejects disabled/removed
  and expired-deprecated suites; emergency `disable` immediately removes a
  suite from selection. Policy `suite_floor` / `min_suite_floor` may only rise.
- Identity documents (`DidDocument` plus signed verification methods) bind
  per-suite keys to a root. `SuccessorRecord` chains are signed with monotonic
  versions and overlap windows; branching, rollback, invalid signatures, and
  use after a terminal compromise record are rejected.

## Key custody

`net-keystore` stores node and user identity keys with explicit unlock policy:

- Node keys are unattended and unlocked from an OS keystore binding (Keychain,
  Secret Service, DPAPI) with a user-private encrypted file fallback when the
  OS backend is unavailable. User identity keys require explicit passphrase
  unlock (minimum 8 characters), have a bounded session (default 15 minutes),
  and idle re-lock (default 5 minutes).
- Software ML-DSA-87 keys are derived from a seed and wrapped by a DEK. The DEK
  is protected by the OS keystore binding or an Argon2id-derived fallback key.
  This is honest software custody: it does not claim hardware-backed
  post-quantum signing, and keys are extractable while unlocked.
- Secret material uses zeroizing buffers, redacted `Debug`, and is never
  serialized into config, logs, UI, diagnostics, or support bundles.
- Memory-protection plans attempt locking/dump exclusion best-effort; failures
  are reported but do not silently substitute a weaker mode.
- Role identity requirements: desktop creates node + user keys; headless-relay,
  field-relay, and appliance create node keys only; `ci` persists no identity.

### Recovery, ceremony, and rotation

- GF(256) Shamir secret sharing (`split_secret`/`combine_shares`) validates
  threshold/count, rejects duplicate shares, zeroizes shares, and redacts debug
  output. `RecoveryPolicy`/`SignedRecoveryPolicy` delegate recovery to a named
  principal with threshold metadata.
- Off-air `CeremonyBundle` carries a DID document, ML-KEM-1024 public key, and
  optional recovery policy; `accept_ceremony`/`finish_ceremony` perform ML-KEM +
  PSK agreement via HKDF-SHA384 over a caller transcript. A skipped ceremony
  downgrades trust to TOFU (UI surfaces this state; it is an explicit field
  usability limitation).
- Rotation and incident procedures are in
  [runbooks/identity-rotation.md](runbooks/identity-rotation.md) and
  [runbooks/incident-response.md](runbooks/incident-response.md).
- `SigningPool` runs bounded ML-DSA sign/verify work queues with backpressure,
  panic containment, and worker joins on drop.

## pq-UCAN capabilities and delegation

Capabilities are signed ML-DSA-87 delegation tokens linked by token ids
(SHA-384, 48 bytes; token version 1; max chain depth 8):

- A delegation carries issuer, audience, subject, capability set, lease,
  optional parent token id, nonce (16 bytes), and signature. A root chain must
  have issuer == subject; each hop must attenuate its parent capability set and
  lease, keep the subject unchanged, and form a linear proof link.
- Capabilities include message send/moderation, media send/receive, VPN
  forwarding, blob byte ranges (with root hash 48 bytes), site write paths,
  plugin invocation, and admin session scopes.
- Lease evaluation uses injected `TimeConfidence`, never ambient clocks;
  uncertainty spanning a lease boundary fails closed.
- `InvocationBinding` (nonce 16 bytes, session/TLS exporter binding 48 bytes)
  binds invocations to a capability and active session. Revocation bundles are
  signed, carry a monotonic epoch and revoked token ids, reject untrusted
  issuers/bad signatures/stale or future epochs/replay, and have a maximum
  bundle age of 90 days.
- Envelope carriage rules: E0 uses `E0Grant` (8-byte handle + 8-byte
  HMAC-SHA384 tag; MAC key ≥32 bytes); E1 uses a per-session chain encoding;
  E2+ binds `InvocationBinding` to the TLS exporter/session hash. Per-message
  chains are allowed only at E2+. Migration/resumption clears path-bound
  authority until re-evaluated.

## Admin sessions and the local API

`netd` mints a per-launch random bearer token and attenuated session chains at
startup and writes them to a user-private session file (`0600` on Unix,
normally `<state-dir>/netd-session.json`):

- Admin scopes: `session:read`, `session:config`, `session:workload`, and
  `session:emergency`; the root admin chain covers `session:*` and a read-only
  child is attenuated to `session:read`.
- The CLI, desktop shell, and loopback web bridge use these credentials
  server-side; the renderer never sees raw tokens or chains. Web mode requires
  the token on every API call and checks Host/Origin, rejecting cookies.
- Capability delegation inbox surfaces requests as effect previews with
  provenance chains, scopes, expiry, and scoped one-click revocation; raw
  tokens and encodings are never displayed (encodings/CIDs/byte ranges live
  behind a developer disclosure). Revocation takes effect for future use
  immediately.
- Local IPC uses user-scoped Unix sockets/Named Pipes with peer credential
  validation; same-user processes remain in the local trust boundary.

See [user-guide.md](user-guide.md), [settings-reference.md](settings-reference.md)
for the `keystore:` handle syntax, and [threat-model.md](threat-model.md) for
custody and local-boundary residual risks.
