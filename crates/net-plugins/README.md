# quantlinks-net-plugins

Sandboxed Wasmtime Component Model plugin host with WIT capabilities, attenuated tokens, resource limits, and local IPC.

## Responsibilities and boundaries

Plugins are deny-by-default. Manifests bind attenuated pq-UCAN tokens, resource quotas, and lifecycle supervision; plugin IPC is schema-enforced over local sockets or named pipes.

Key modules and entrypoints: `error`, `host`, `ipc`, `lifecycle`, `limits`, `manifest`, `runtime`, `sandbox`, `token`, `wit`.

## Testing

```sh
cargo test -p quantlinks-net-plugins --all-targets --all-features
```

## Related documentation

- [plugins-guide.md](../../docs/plugins-guide.md)
- [limits.md](../../docs/limits.md)
