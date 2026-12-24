# quantlinks-net-verification

Cross-role conformance vector verification, commons acceptance fixtures, and continuous-verification helpers.

## Responsibilities and boundaries

The crate provides the `quantlinks-verify` binary used by CI and release guards to check published CC BY 4.0 role/service vectors. Vectors and the verifier are checked from a source checkout.

Key modules and entrypoints: crate-root verification helpers and the `quantlinks-verify` binary.

## Testing

```sh
cargo test -p quantlinks-net-verification --all-targets --all-features
```

## Related documentation

- [verification.md](../../docs/verification.md)
- [README.md](../../docs/vectors/README.md)
