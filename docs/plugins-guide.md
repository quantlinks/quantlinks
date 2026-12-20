# Plugins guide

`net-plugins` provides a sandboxed Wasmtime Component Model plugin host with
signed manifests, attenuated capability tokens, resource accounting, local IPC,
and lifecycle supervision. Plugins are disabled by default and are not
available on E0/field-relay or headless-relay surfaces.

## Enabling plugins

```toml
[plugins]
enabled = true
max_memory_bytes = 16777216   # 16 MiB default, hard cap 1 GiB
max_fuel = 10000000           # fuel per instance, hard cap 10,000,000,000
max_disk_bytes = 67108864     # 64 MiB default
```

Enable through a staged plan on the Network surface or `netctl config plan`
with `--expected-generation N` and one of `--desired TOML`, `--file PATH`, or
`--patch PATH`, then `netctl --confirm config apply` with the same generation
and desired/file/patch flags. Plugin runtime requires `Plugins` surface
authority and the `plugin-host` workload (desktop roles; rejected on
field-relay/headless-relay).

## Signed plugin manifests

Manifest schema version is `1`; serialized signed manifests are limited to
1 MiB. `PluginManifest` fields:

| Field | Meaning / restriction |
| --- | --- |
| `schema_version` | Must be `1`. |
| `plugin_id` | Stable identifier, 1–64 valid characters. |
| `plugin_version` | Valid semantic/version string. |
| `world` | One WIT world: `wasi:http/service`, `wasi:http/middleware`, `p2p:service/chat`, or `p2p:service/blobs`. |
| `publisher` | Publisher `did:key`; must match signing key. |
| `entry` | Exported component entry function, 1–64 valid characters. |
| `resources` | 1–64 unique resource patterns (for example `chat/*`). |
| `limits` | `max_memory_bytes`, `max_fuel`, `max_disk_bytes`, all non-zero; memory ≤ 1 GiB, fuel ≤ 10,000,000,000. |

Manifests are signed with ML-DSA-87 over the domain separator
`quantlinks.plugin.manifest.v1` followed by canonical manifest JSON.
`SignedPluginManifest::verify` validates schema, publisher DID, resource
patterns, limits, and signature. Invalid publisher keys or signatures fail
closed.

## Tokens and scopes

Plugins receive `BoundPluginToken` values bound to the plugin manifest digest
and attenuated from a parent pq-UCAN chain. Resource patterns are enforced by
the host; the plugin never receives raw parent bearer tokens. Token scope is
shown in the Plugins surface alongside workload state and memory/disk/fuel
accounting. Revoke a delegation from Peers & Requests to block future use.

## Sandbox and resource limits

- The default `SandboxConfig` is deny-all: filesystem, environment, network,
  and IP-name lookup are denied unless explicitly enabled by the host policy.
  WASI 0.3 access policy is deny-by-default and exposes only opaque resource
  handles (`HostResource`/`OpaqueResourceHandle`) to guest components.
- Runtime limits are enforced per instance: linear memory, fuel, and disk
  quota. `ResourceAccounting` returns typed failures (`FuelExhausted`,
  `MemoryLimitExceeded`, `DiskQuotaExceeded`) instead of exceeding quotas.
- Host channel queue depth is 64 and host chat message size is capped at
  4,096 bytes. Malformed manifests and IPC inputs are fuzzed; quota abuse soak
  tests assert fail-closed accounting.
- Residual risk: Wasmtime/WASI 0.3 maturity and upstream JIT/component-model
  defects remain upstream dependencies; the host does not claim to fix them.
  See [threat-model.md](threat-model.md).

## IPC and lifecycle

Plugins communicate over schema-enforced gRPC-like local IPC service
`p2p.plugins.v1.PluginIpc` with `/Invoke` and `/Health` paths over Unix domain
sockets or Windows Named Pipes. Requests are bounded and validated before
dispatch.

`PluginSupervisor` manages lifecycle states (created/starting/running/failed,
etc.) and health observations with failure containment, restart backoff, and a
crash-loop cap (default restart policy: base 250 ms, max 30 s, max 5 restarts
per 60 s window; health failure threshold 3 consecutive unhealthy checks; CPU
throttle at 75% of budget and terminate above limits). Failed plugin workloads
retain their terminal cause so operators can distinguish crashes from policy
refusals. Plugin processes never receive host keys or raw session tokens.

## Inspecting plugins

Use `netctl plugins` or `netctl workloads --json` for workload status, and the
Plugins surface for token scope, fuel, memory, and disk accounting. Missing
accounting is shown as unavailable rather than fabricated. `netctl workload-action
plugin-<id> start|stop|restart --confirm` performs supervised
lifecycle actions where authorized. See [programs.md](programs.md) for the CLI
and [limits.md](limits.md) for the consolidated numeric limits.
