# quantlinks-net-release

Reproducible release tooling: SBOM generation, signed manifest assembly/verification, offline key-index handling, and localized docs-site generation.

## Responsibilities and boundaries

The crate provides the `net-release`, `quantlinks-update-server`, and `quantlinks-docs` binaries. Release signing accepts public keys only; private keys remain offline or in an HSM.

Key modules and entrypoints: `docsgen`, `error`, `offline`, `release`, `update_server`.

## Testing

```sh
cargo test -p quantlinks-net-release --all-targets --all-features
```

## Related documentation

- [release-engineering.md](../../docs/release-engineering.md)
- [release-process.md](../../docs/release-process.md)
- [update-signing.md](../../docs/update-signing.md)
