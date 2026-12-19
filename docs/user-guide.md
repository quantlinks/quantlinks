# User guide

This guide covers day-to-day use of a quantlinks node through the desktop/web
control plane and `netctl`. For installation see [install.md](install.md); for
service and recovery operations see [operator-guide.md](operator-guide.md).

## Identity and roles

A node has one post-quantum identity (`did:key`, ML-DSA-87) with suite- v1
ML-KEM-1024 session establishment. Node roles select the exposed surface:

| Role | Use |
| --- | --- |
| `desktop` | Workstation control plane with UI and full local workloads |
| `headless-relay` | Server/relay appliance without desktop UI |
| `field-relay` | E0 constrained parcel/radio surface; requires signed spectrum policy to transmit |
| `appliance` | Fixed-function managed node |
| `ci` | Ephemeral test node with no persisted identity |

Dedicated role entrypoints (`quantlinks-transport`, `-relay`, `-gateway`,
`-bootstrap`, `-propagation`, `-identity`, `-update-server`,
`-telemetry-collector`) are described in `roles.md`.

## Connecting the UI

Launch the desktop app or start the local loopback web admin:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks" --web --web-port 9443
```

The web admin binds loopback only and requires the per-launch token from the
user-private session file. The renderer never holds keys and talks only to the
local `net-api` bridge.

### UI surfaces

- **Overview:** role, active preset, generation, peer paths, airtime/duty-cycle,
  suite status, and qlog-backed telemetry.
- **Connect:** choose an intent preset (Fast transfer, Private browse, Anonymous,
  LAN mesh, Field, Deep space) and review protection/exposure before planning.
- **Peers & Requests:** delegation requests appear as effect previews with
  provenance and scoped revocation; raw tokens are never displayed by default.
- **Transfers:** active and recent work, workload state, progress, and queue.
- **Sites:** `p2p://` gateway/site configuration and asset provenance.
- **Media:** push-to-talk, one-way video, and async media session status.
- **Plugins:** scoped plugin tokens plus memory, disk, and fuel accounting.
- **Network:** effective network/VPN keys with provenance, route/kill-switch
  state, config plan/apply diff, and explicit confirmation.
- **Policy:** effective policy provenance and suite status.
- **Resilience:** contact-plan state and delivery estimates on constrained links.
- **Diagnostics:** qlog viewer, link budget, resolver leak test, unified
  service/host metrics dashboard, applications/source probes, redacted support
  bundle prepare/review/write, doctor inspect/repair, and signed release update
  plan/apply from local files or allowlisted URLs with verified diff, explicit
  confirmation, and activation/rollback results.
- **Settings:** schema-driven forms with complete provenance; changes are staged
  as previews and applied only through Network plan/apply.
- **Docs:** versioned in-app documentation anchored to this build.

## Common CLI workflows

`netctl` reads defaults from `--state-dir`, `--role`, `--socket`, and
`--session-file`; `--json` gives machine-readable output. Destructive actions
require `--confirm`/`--yes`.

```sh
# Status and diagnostics
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop logs --max-lines 200

# Config/policy provenance and plan/apply
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop policy explain
netctl --state-dir "$STATE" --role desktop crypto status
netctl --state-dir "$STATE" --role desktop config plan --patch patch.toml --json
netctl --state-dir "$STATE" --role desktop config apply --patch patch.toml --confirm

# Signed update plan/apply
netctl --state-dir "$STATE" --role desktop update plan --manifest signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update apply --manifest signed-manifest.json --artifact quantlinks.tar.gz --confirm

# Workloads and network
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop workload-action --id control-plane --action restart --confirm
netctl --state-dir "$STATE" --role desktop emergency-stop --confirm
```

Use `netctl help` or `netctl <command> --help` for exact flags; see
[cli-reference.md](cli-reference.md).

## Privacy and safety defaults

- Telemetry is disabled by default and only exports to an operator-selected
  OTLP endpoint when explicitly configured; the reference collector is opt-in.
- The desktop/Tauri renderer is unprivileged and never sees raw keys/tokens.
- Support bundles are redacted locally and require review before export.
- Relay/gateway/DHT/bootstrap are optional self-hosted roles; zero-gateway
  direct operation is supported and tested.
- Emergency stop aborts workloads, tears down tunnels, restores host network
  state, and preserves identity and airtime/regulatory ledgers.

## Where to go next

- [configuration-guide.md](configuration-guide.md) — config files, policy, and
  generated references.
- [operator-guide.md](operator-guide.md) — headless roles, services, updates,
  and recovery.
- [troubleshooting.md](troubleshooting.md) — diagnostics and common fixes.
- `vectors/README.md` — conformance vector instructions.
