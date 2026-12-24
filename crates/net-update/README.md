# quantlinks-net-update

Signed anti-rollback updates with ML-DSA-87 + LMS/XMSS verification, offline signing, delta checks, slot rollback, and SBOM hooks.

## Responsibilities and boundaries

Update manifests are verified with CNSA 2.0 release signatures and a monotonic counter stored outside install slots. Activation is health-gated and can roll back to the previous slot.

Key modules and entrypoints: `counter`, `engine`, `error`, `manifest`, `offline`, `remote`, `sbom`, `signature`, `slots`.

## Testing

```sh
cargo test -p quantlinks-net-update --all-targets --all-features
```

## Related documentation

- [update-signing.md](../../docs/update-signing.md)
- [release-engineering.md](../../docs/release-engineering.md)
