# net-auth

pq-ucan capability delegation, attenuation, leases, revocation epochs, and
`did:key` principals for quantlinks.

## Model

- **Principals**: `DidKey` encodes an ML-DSA-87 verification key as
  `did:key:z...` using multicodec `0x1212` and base58btc.
- **Delegations**: signed, domain-separated canonical tokens with issuer,
  audience, subject, capabilities, lease, optional parent `TokenId`, nonce, and
  signature. Token IDs are SHA-384 over the canonical token encoding.
- **Capabilities**: `/msg/send`, moderation, `/media/send`, `/media/receive`,
  `/vpn/forward`, blob byte ranges, site write paths, plugin invocation, and
  session admin scope. Child capabilities must attenuate a parent grant.
- **Verification**: deterministic `verify_chain` enforces signatures, root
  issuer == subject, linear proof links, unchanged subject, per-hop attenuation,
  lease containment, depth `MAX_CHAIN_LEN = 8`, time confidence, and revocation.
- **Leases and time confidence**: callers inject `TimeConfidence`; no clock is
  read in this crate. Any uncertainty spanning the lease boundary fails closed
  with `InsufficientTimeConfidence`.
- **Revocation**: signed `RevocationBundle`s carry a monotonic epoch and revoked
  token IDs. `RevocationState::apply_bundle` rejects untrusted issuers, bad
  signatures, stale/future bundles, and replayed/older epochs.
- **Envelope carriage**: E0 uses `E0Grant` (8-byte handle + 8-byte
  HMAC-SHA384 tag), E1 uses a per-session chain encoding, E2+ binds
  `InvocationBinding` to a SHA-384 session/TLS exporter hash. Per-message
  chains are allowed only at E2+.
- **Admin tokens**: `mint_session_admin_token` creates a session-scoped admin
  delegation rooted at the daemon identity.

## Tests and verification

- `tests/phase3.rs`: property-style attenuation/expansion tests, chain
  verification and depth limits, lease/time-confidence tests, revocation epoch
  and replay tests, invocation bindings, E0/E1 carriage, admin tokens.
- `fuzz/fuzz_targets/decode_auth_objects.rs`: cargo-fuzz decoder target.
- `kani/attenuation.rs`: Kani harnesses for attenuation/lease monotonicity
  (wired into CI in Phase 24).
- Published conformance notes: `docs/vectors/net-auth.md` (CC BY 4.0).

Absorbed from the Phase 3 plan: `pq-ucan` crate itself is not linked because
its classical algorithm surface and separate aws-lc-rs pin conflict with the
strict Suite v1 provider boundary; this crate mirrors the UCAN 1.0 delegation
model (`ucan/dlg@1.0.0`) locally on top of `net-crypto` ML-DSA-87.
