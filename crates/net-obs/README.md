# quantlinks-net-obs

Structured redacted logging, metrics, qlog sampling/rotation, opt-in OTLP export, and support bundles.

## Responsibilities and boundaries

Observability data is redacted before export or support-bundle creation. The crate also provides the `quantlinks-telemetry-collector` binary entrypoint and bounded retention primitives.

Key modules and entrypoints: `collector`, `error`, `host`, `metrics`, `pipeline`, `qlog`, `redaction`, `support`.

## Testing

```sh
cargo test -p quantlinks-net-obs --all-targets --all-features
```

## Related documentation

- [observability-guide.md](../../docs/observability-guide.md)
- [threat-model.md](../../docs/threat-model.md)
