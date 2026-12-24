# quantlinks-net-config

Layered declarative TOML configuration with JSON Schema, restrict-only policy resolution, provenance, explain views, and plan/apply diffs.

## Responsibilities and boundaries

Configuration is layered so child layers can only restrict parent settings. The crate owns schema generation, validation, provenance, and typed config plans.

Key modules and entrypoints: `error`, `loader`, `patch`, `plan`, `policy`, `provenance`, `resolver`, `schema`.

## Testing

```sh
cargo test -p quantlinks-net-config --all-targets --all-features
```

## Related documentation

- [configuration-guide.md](../../docs/configuration-guide.md)
- [settings-reference.md](../../docs/settings-reference.md)
- [config-reference.md](../../docs/config-reference.md)
