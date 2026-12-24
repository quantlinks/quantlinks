# quantlinks-net-telemetry-collector

Authenticated telemetry ingestion and k-anonymous public dataset aggregation.

## Responsibilities and boundaries

Nodes enroll their ML-DSA-87 public key through an owner/admin capability and sign public-safe observation batches. Public output contains only aggregates above the anonymity threshold.

Key modules and entrypoints: `server`.

## Testing

```sh
cargo test -p quantlinks-net-telemetry-collector --all-targets --all-features
```

## Related documentation

- [observability-guide.md](../../docs/observability-guide.md)
- [threat-model.md](../../docs/threat-model.md)
