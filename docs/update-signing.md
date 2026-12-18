# Offline release signing

Release manifests for the quantlinks updater are signed with **both**:

1. **ML-DSA-87** over the canonical manifest bytes
   (`quantlinks.update.manifest.v1\n` followed by deterministic JSON).
2. A **stateful LMS/HSS or XMSS-SHA2_10_256** signature over the same bytes,
   following NIST SP 800-208 / RFC 8554 / RFC 8391.

The daemon (`net-update`) performs verification only. It never holds, imports,
or advances stateful signing keys. The one-time LMS/XMSS key index is owned and
atomically advanced by the external offline signer or HSM through the
`net_update::OfflineManifestSigner` interface and `sign_manifest_offline`
helper (`crates/net-update/src/offline.rs`). A signing tool implementation must:

- keep LMS/XMSS key state and the current leaf/winter-digit index in offline
  HSM storage or an air-gapped signer rather than next to the daemon;
- persist the advanced key state before publishing a signature so a one-time
  index is never reused;
- refuse to sign after key exhaustion; and
- return only signatures and the public manifest to the online control plane.

The updater pins ML-DSA and LMS/XMSS public keys in `ReleaseTrustRoot`, rejects
unverified manifests or channels outside policy, and enforces a monotonic
signed counter stored at a path outside the replaceable installation slots.
Post-activation health failures automatically roll back to the previous slot
without operator involvement.

## Release tooling

`net-release` wraps the Phase 20 verifier for release pipelines: it generates a
CycloneDX 1.5 SBOM from `cargo metadata`, builds unsigned manifests with attached
SBOM digests, emits canonical signing bytes for an offline signer/HSM, assembles
externally produced signatures, and verifies artifacts/channels/SBOMs. The
one-time LMS/XMSS index ledger (`FileKeyIndex` / `IndexedOfflineSigner`) persists
an advanced index atomically before signing, burning an index on failure rather
than reusing it. See `docs/release-engineering.md` for commands, packaging, and
supply-chain workflow; no private keys are accepted by CI or stored in the repo.
