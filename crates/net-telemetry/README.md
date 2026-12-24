# quantlinks-net-telemetry

Typed consent-based telemetry fields and privacy-preserving public projections.

## Responsibilities and boundaries

Telemetry egress is off by default. Public projections are rebuilt from an explicit public-safe observation type, with no fields for private identifiers, per-peer data, or content.

Key modules and entrypoints: crate-root typed field, consent, and public-projection types.

## Testing

```sh
cargo test -p quantlinks-net-telemetry --all-targets --all-features
```

## Related documentation

- [observability-guide.md](../../docs/observability-guide.md)
- [threat-model.md](../../docs/threat-model.md)
