# User guide

This guide covers day-to-day use through the shared desktop/web control plane
and `netctl`. For installation see [install.md](install.md); for services and
recovery see [operator-guide.md](operator-guide.md). Every feature area has a
dedicated guide in the navigation.

## Identity, roles, and restrictions

A node has one post-quantum identity (`did:key`, ML-DSA-87) and uses suite v1
(ML-KEM-1024 session establishment, AES-256-GCM, SHA-384/512, HKDF-SHA384).

| Role | Use | Key and surface restrictions |
| --- | --- | --- |
| `desktop` | Workstation control plane | Node + optional user identity key; all surfaces and workloads |
| `headless-relay` | Server/relay appliance | Node key only; no desktop UI, plugins, media, or site backend |
| `appliance` | Fixed-function managed node | Same surface set as headless-relay |
| `field-relay` | E0 constrained-site relay | Node key only; E0 parcel surface only; requires signed spectrum policy to transmit |
| `ci` | Ephemeral test node | No persisted identity; control-plane API only |

See [roles.md](roles.md) for the full role/surface/workload matrix and
[identity-guide.md](identity-guide.md) for keys, recovery, and delegation.

## Start and connect

Launch the desktop app, or start a local loopback web admin:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks" \
  --web --web-port 9443
```

The web admin binds loopback only, is disabled by default, and writes a
user-private session file (`netd-session.json`) containing the per-launch
bearer token and scoped admin/read-only chains. The renderer never holds keys
or tokens; all calls use the local `net-api` boundary with Host/Origin/token
checks and no cookie sessions. `scripts/dev.sh` launches the development build
and opens an authenticated URL for convenience.

## UI surfaces and workflows

- **Overview:** role, active preset, configuration generation, envelope,
  connection state, peers, queue depth, airtime utilization, suite state,
  contact window, per-path paths/RTT, and policy provenance. Refresh reloads
  live state.
- **Connect:** choose Fast transfer, Private browse, Anonymous, LAN mesh, Field,
  or Deep space and review its protection and exposure statement. Selecting a
  preset produces a typed plan; applying requires reviewing the diff and
  explicit confirmation.
- **Peers & Requests:** pending capability delegations show the requester,
  effect preview (action, resource scope, expiry), provenance chain, scoped
  capabilities, and a developer disclosure for encodings/CIDs/byte ranges.
  Revoking a delegation affects future use immediately. Raw tokens are never
  displayed.
- **Transfers:** supervised transfer workloads with lifecycle state, terminal
  cause, and restart count. See [content-guide.md](content-guide.md) for blob
  verification, resume, quotas, and tickets.
- **Sites:** site/site-gateway workloads and alias provenance; `p2p://` site
  resolution/manifests/gateway details are in [content-guide.md](content-guide.md).
- **Media:** media workloads plus PTT/video/async-note session events and
  bitrate. Live media is refused at E0; deep space uses asynchronous notes. See
  [content-guide.md](content-guide.md).
- **Plugins:** plugin workloads, token scope, and fuel/memory/disk accounting.
  Plugin runtime is disabled by default and unavailable on headless/field
  surfaces. See [plugins-guide.md](plugins-guide.md).
- **Network:** effective network/routing/resolver/VPN keys with provenance; a
  kill switch control that stages `vpn.kill_switch` into the desired TOML;
  emergency stop (explicit confirmation); and Plan/Apply for the desired TOML
  patch. Kill-switch changes require Plan → confirmation → Apply. Applying a
  plan updates the configuration generation; emergency stop is idempotent and
  completes even when the transmit queue is empty.
- **Policy:** suite status and effective policy provenance. Policy layers may
  restrict lower layers only. See [policy.md](policy.md).
- **Resilience:** effective resilience/contact-plan settings, contact-window
  and airtime state, and transfer delivery estimates. See
  [constrained-guide.md](constrained-guide.md).
- **Diagnostics:** bounded qlog/log viewer, link budget, resolver leak test,
  redacted support-bundle prepare/review/write, doctor inspect/repair, signed
  update plan/apply (local file or allowlisted URL), unified service metrics,
  and optional service probes. See [observability-guide.md](observability-guide.md)
  and [update-signing.md](update-signing.md).
- **Settings:** schema-driven forms for every configuration field, showing
  description, default, constraints, effective value, and provenance chain.
  Editing stages a proposal in memory. **Stage settings preview** writes a
  typed TOML patch and opens Network with that draft; nothing is applied until
  Network Plan, diff review, and confirmation. See
  [settings-reference.md](settings-reference.md).
- **Docs:** versioned in-app documentation pinned to build anchors with
  contextual help links on every control.

### Plan, confirm, and apply

Every configuration mutation in the UI uses the same safety flow:

1. Stage or edit desired TOML (Connect preset, Settings, kill switch, or canvas).
2. Select **Plan configuration** to fetch a typed diff, predicted airtime impact,
   affected envelopes, torn-down sessions/tunnels, and suite/contact-plan
   implications.
3. Review the diff and check the explicit confirmation box.
4. Apply with the expected generation and an idempotency key; stale plans fail
   rather than overwriting newer configuration.

Editing desired TOML after planning invalidates the displayed plan; plan again
and confirm.

## Common CLI workflows

`netctl` reads defaults from `--state-dir`, `--role`, `--socket`, and
`--session-file`; `--json` emits machine-readable output. Destructive actions
require `--confirm`/`--yes`.

```sh
# Status and diagnostics
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop logs --max-lines 200
netctl --state-dir "$STATE" --role desktop events --after-sequence 0

# Config/policy provenance and plan/apply
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop policy explain
netctl --state-dir "$STATE" --role desktop crypto status
netctl --state-dir "$STATE" --role desktop resilience explain
netctl --state-dir "$STATE" --role desktop config plan --expected-generation 0 \
  --patch patch.toml --json
netctl --state-dir "$STATE" --role desktop config apply --expected-generation 0 \
  --patch patch.toml --confirm

# Workloads, peers, requests, and network
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop peers --json
netctl --state-dir "$STATE" --role desktop requests --json
netctl --state-dir "$STATE" --role desktop network --json
netctl --state-dir "$STATE" --role desktop leak-test --json
netctl --state-dir "$STATE" --role desktop emergency-stop --reason "operator" --confirm

# Signed update plan/apply
netctl --state-dir "$STATE" --role desktop update plan --manifest signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update apply --manifest signed-manifest.json \
  --artifact quantlinks.tar.gz --confirm
```

Use `netctl help` or `netctl <command> --help` for exact flags; see
[cli-reference.md](cli-reference.md) and [programs.md](programs.md).

## Privacy and safety defaults

- Telemetry is disabled by default; optional OTLP export only sends to an
  explicitly configured endpoint and is redacted.
- The renderer is unprivileged and never sees raw keys, token values, or
  session chains. Web admin is loopback-only and off by default.
- Support bundles are redacted locally, previewed with a digest and redaction
  counts, and written only after reviewer + digest + explicit confirmation.
- Relay, gateway, DHT, bootstrap, update-server, and telemetry-collector roles
  are optional self-hosted roles; direct zero-gateway operation is supported.
- Emergency stop aborts transfers, tears down tunnels, unannounces, restores
  host routing/resolver/firewall, clears the transmit queue, and preserves
  identity and airtime/regulatory ledgers.
- Raw session files, tokens, private keys, and plaintext payloads must never be
  exported or shared. See [security policy](../SECURITY.md),
  [threat-model.md](threat-model.md), and [limits.md](limits.md).

## Where to go next

- [configuration-guide.md](configuration-guide.md) — config layers, policy, and references
- [settings-reference.md](settings-reference.md) — every setting and restriction
- [features.md](features.md) — feature catalog and status
- [operator-guide.md](operator-guide.md) — headless roles, services, updates, recovery
- [troubleshooting.md](troubleshooting.md) — diagnostics and common failures
