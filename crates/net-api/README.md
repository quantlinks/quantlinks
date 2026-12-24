# quantlinks-net-api

Versioned proto3 management API, JSON transcoding, admin session authority, idempotent plan/apply, and push events.

## Responsibilities and boundaries

The crate defines the local management API surface used by `netd`, `netctl`, and the shared UI. It also exposes generated API documentation metadata and the local IPC request/response protocol.

Key modules and entrypoints: `actions`, `auth`, `docs`, `error`, `json`, `local_protocol`, `messages`, `service`, `tonic_service`.

## Testing

```sh
cargo test -p quantlinks-net-api --all-targets --all-features
```

## Related documentation

- [api-reference.md](../../docs/api-reference.md)
- [app-guide.md](../../docs/app-guide.md)
