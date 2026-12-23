# Sandboxed user-contributed services

Plugins are signed WebAssembly Component Model services hosted in a deny-by-
default WASI sandbox. They receive attenuated capability tokens instead of raw
host tokens, with enforced memory, fuel, and disk accounting.

![Plugins surface with token scope and resource accounting](../assets/screenshots/plugins.png "Plugins surface")

## Enable and inspect plugins

1. Choose a role with the `Plugins` surface (`desktop` only). Plugins are
   disabled by default and unavailable on E0/field-relay or headless-relay.
2. Stage and apply plugin configuration through Network plan/apply (or
   `netctl config plan/apply`):

```toml
[plugins]
enabled = true
max_memory_bytes = 16777216
max_fuel = 10000000
max_disk_bytes = 67108864
```

3. Publish signed manifests: schema version 1, world (`wasi:http/service`,
   `wasi:http/middleware`, `p2p:service/chat`, or `p2p:service/blobs`),
   publisher `did:key` matching the signing key, entry function, 1–64 resource
   patterns, and non-zero limits. Manifests are signed with ML-DSA-87 over the
   `quantlinks.plugin.manifest.v1` domain separator.
4. Open **Plugins** to see lifecycle state, terminal cause, restart count, and
   the **Plugin token scope and resource accounting** card with fuel, memory,
   and disk usage. Missing accounting is shown as unavailable, never fabricated.

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop plugins --json
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop --confirm \
  workload-action plugin-notes restart
```

Revoke a delegation from **Peers & Requests** or
`netctl --confirm revoke-delegation <ID>` to block future use.

## Sandbox guarantees and limits

- Default `SandboxConfig` denies filesystem, environment, network, and
  IP-name lookup unless host policy explicitly enables access; guests receive
  only opaque resource handles.
- Runtime limits fail closed with typed errors (`FuelExhausted`,
  `MemoryLimitExceeded`, `DiskQuotaExceeded`).
- Host IPC queues are bounded (64) and host chat messages are capped at 4 KiB.
- Wasmtime/WASI upstream maturity and JIT/component-model defects remain
  residual dependencies; see [threat-model.md](../threat-model.md) and
  [plugins-guide.md](../plugins-guide.md).
