# quantlinks-net-supervisor

Workload lifecycle state machine, restart backoff/crash-loop cap, health checks, resource governors, and idempotent emergency stop.

## Responsibilities and boundaries

The supervisor coordinates deterministic lifecycle transitions and bounded restart policy for daemon-managed workloads. Emergency stop hooks run in a stable order and are idempotent.

Key modules and entrypoints: `emergency`, `error`, `governor`, `health`, `lifecycle`, `restart`, `supervisor`.

## Testing

```sh
cargo test -p quantlinks-net-supervisor --all-targets --all-features
```

## Related documentation

- [operator-guide.md](../../docs/operator-guide.md)
- [app-guide.md](../../docs/app-guide.md)
