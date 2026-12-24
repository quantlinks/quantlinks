# quantlinks-net-local-ipc

Cross-platform user-scoped local IPC endpoint, listener, connection, and peer-credential primitives.

## Responsibilities and boundaries

The crate is intentionally free of crypto and API dependencies so Linux and Windows IPC paths can be checked from any development host. It uses Unix domain sockets or Windows named pipes with user-scoped addressing.

Key modules and entrypoints: crate-root public types (`LocalEndpoint`, `LocalListener`, and credential/framing helpers).

## Testing

```sh
cargo test -p quantlinks-net-local-ipc --all-targets --all-features
```

## Related documentation

- [api-reference.md](../../docs/api-reference.md)
