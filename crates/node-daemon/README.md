# quantlinks-node-daemon

Privileged netd daemon assembly with local authority binding, role-scoped surfaces, crash reconciliation, plan/apply wiring, and service integration.

## Responsibilities and boundaries

This crate owns the daemon lifecycle, host authority, local management API server, messaging worker wiring, and role entrypoints (`netd` plus the dedicated role binaries). Privileged harnesses provide host-network adapters for testing.

Key modules and entrypoints: `audit`, `daemon`, `error`, `fastpath`, `frame_transport`, `host`, `host_platform`, `identity`, `journal`, `local`, `local_auth`, `mesh`, `mesh_link`, `messaging`, `obs`, `policy`, `radio`, `resolver_host`, `resource`, `role`, `role_entry`, `service`, `support`, `support_agent`, `telemetry`, `telemetry_ingest`, `time_source`, `update`, `web`, `workloads`.

## Testing

```sh
cargo test -p quantlinks-node-daemon --all-targets --all-features
```

## Related documentation

- [operator-guide.md](../../docs/operator-guide.md)
- [roles.md](../../docs/roles.md)
- [quickstart.md](../../docs/quickstart.md)
