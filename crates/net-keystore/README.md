# quantlinks-net-keystore

Key custody for node and user identity keys with OS keystore bindings, Argon2id fallback, wrapped ML-DSA-87 keys, rotation, and recovery shares.

## Responsibilities and boundaries

Software keys are wrapped by a data-encryption key stored in an OS keystore binding or an Argon2id-derived fallback. Secret material is zeroized and redacted; this crate does not claim hardware-backed post-quantum signing.

Key modules and entrypoints: `argon`, `backend`, `error`, `keystore`, `protection`, `secret`.

## Testing

```sh
cargo test -p quantlinks-net-keystore --all-targets --all-features
```

## Related documentation

- [identity-guide.md](../../docs/identity-guide.md)
- [threat-model.md](../../docs/threat-model.md)
