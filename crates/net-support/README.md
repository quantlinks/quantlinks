# quantlinks-net-support

Private support-inbox invitations, one-bundle grants, and scoped reader authorization.

## Responsibilities and boundaries

A support inbox separates submission permissions from reader capabilities. Reader scopes are explicit, expiring, and immediately revocable; bundle contents are opaque untrusted bytes.

Key modules and entrypoints: `package`, `transport`.

## Testing

```sh
cargo test -p quantlinks-net-support --all-targets --all-features
```

## Related documentation

- [observability-guide.md](../../docs/observability-guide.md)
- [threat-model.md](../../docs/threat-model.md)
