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

`net-release` wraps the updater verifier for release pipelines: it generates a
CycloneDX 1.5 SBOM from `cargo metadata`, builds unsigned manifests with attached
SBOM digests, emits canonical signing bytes for an offline signer/HSM, assembles
externally produced signatures, and verifies artifacts/channels/SBOMs. The
one-time LMS/XMSS index ledger (`FileKeyIndex` / `IndexedOfflineSigner`) persists
an advanced index atomically before signing, burning an index on failure rather
than reusing it. See `docs/release-engineering.md` for commands, packaging, and
supply-chain workflow; no private keys are accepted by CI or stored in the repo.


## Reference update server and client fetch path

A minimal self-hostable reference publisher is provided:
`quantlinks-update-server --root <artifact-dir> --listen 127.0.0.1:8080`. It
serves only regular files beneath the artifact root over local HTTP/static
files (path traversal and non-GET/HEAD methods fail closed) and can sit behind
an operator-managed TLS reverse proxy for HTTPS publication. It holds no
private keys and publishes the offline-signed manifest alongside checksums,
SBOM, provenance, and installers.

The updater library exposes bounded HTTP fetch helpers
(`net_update::fetch_http_url`, `net_update::fetch_release_files`). The live
daemon control plane wires the updater through `netd` and `netctl`: start the
daemon with `--update-trust-root dist/trust-root.json --update-channel stable`
and optionally `--update-source http://127.0.0.1:8080` (or configure
`DaemonConfig` through `UpdateControlConfig`), then call
`netctl update plan --manifest dist/signed-manifest.json` or `--manifest-url
http://127.0.0.1:8080/signed-manifest.json` and, after review,
`netctl --confirm update apply --manifest ... --artifact ...` or
`--manifest-url ... --artifact-url ...`. The daemon parses the signed manifest,
fetches allowlisted URLs with bounded HTTP limits, runs
`UpdateEngine::plan`/`apply` over the persistent A/B `FileSlotManager` and
external signed counter store, and returns the verified diff/outcome through
the `PlanUpdate`/`ApplyUpdate` local API RPCs. Signatures, channel,
anti-rollback counter, artifact digest, health check/rollback, and idempotency
semantics remain enforced exactly as above. The `net-release` update-server
integration tests prove the reference server, client fetch, and updater
consumption end to end.

The same daemon exposes `GetDiagnostics`/`netctl diagnostics --json` with
service metadata, subsystem health, runtime/update metrics, qlog retention,
bounded logs, and OS CPU/memory/disk/network/process metrics. Support bundles
are prepared as redacted previews and written only after digest/reviewer
approval under `<state-dir>/support-bundles/`.

Counter-signing state is local to the daemon state directory (`update/slots/`,
`update/counter.json`, and user-private `update/state-key.bin`). The
`state-key.bin` seed signs monotonic counter records and is separate from
release-signing keys, which never enter the daemon or CI. Inline artifact bytes
are accepted for small local/test payloads; larger local artifacts are passed
as a bounded regular file path (64 MiB maximum) resolved by the daemon with
admin session authority.

## Conformance v2 update vectors

`docs/vectors/services-v2.json` includes CC BY 4.0 update manifest/delta/counter
vectors (valid full/delta manifests, tampered delta target, truncated digest,
unsupported schema, valid signed counter, counter replay/tamper, and signature
tamper) verified by `quantlinks-verify conformance`. They complement the
offline signing, anti-rollback counter, and SBOM checks above; they contain only
public deterministic seeds/fixtures and no private key material.
