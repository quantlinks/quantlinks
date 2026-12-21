# CLI reference

This page summarizes every shipped command-line entrypoint. `netd --help`,
`netctl help`, and `<command> --help` are authoritative for a given build.
See [programs.md](programs.md) for per-program purpose and restrictions.

## `netctl`

Thin unprivileged client over the local `net-api` socket/Named Pipe. Global
options may appear before or after the command:

```text
netctl [GLOBAL OPTIONS] <COMMAND> [OPTIONS]

--socket NAME            local socket/Named Pipe endpoint
--session-file PATH      user-only netd session credential file
--state-dir DIR          state directory for defaults (default: quantlinks-state)
--role ROLE              default role for socket/session defaults (default: headless-relay)
--json                   emit JSON output
--confirm | --yes        explicitly confirm destructive actions
-h, --help               show help
```

Connection/session defaults are derived from `--state-dir` and `--role`; the
default session file is `<state-dir>/netd-session.json` and the default role is
`headless-relay`. Exit codes: `1` internal, `2` usage/confirmation, `3` connection or
credentials, `4` API error, `5` authorization.

### Commands

| Command | Flags / arguments | Confirmation | Purpose |
| --- | --- | --- | --- |
| `status` | — | — | Node role, envelope, preset, generation, peers, queue, airtime, suite, contact window, policy provenance |
| `config explain` | — | — | Effective configuration keys with full provenance chain |
| `config plan` | `--expected-generation N`, one of `--desired TOML` or `--file PATH` (`--patch PATH` alias); optional `--idempotency-key` rejected | — | Typed diff, blast radius, airtime, torn-down sessions/tunnels, envelope/suite/contact implications |
| `config apply` | `--expected-generation N`, `--desired TOML` or `--file`/`--patch PATH`, optional `--idempotency-key KEY` | `--confirm` | Apply a reviewed plan against the expected generation |
| `policy explain` | — | — | Effective policy bundle and provenance chain |
| `crypto status` | — | — | Suite/suite state plus crypto config provenance |
| `resilience explain` | — | — | Resilience, contact-plan, and store-and-forward settings provenance |
| `messages` | — | — | List inbound, outbound, and relayed messages with envelope and store-and-forward status |
| `send-message` | — | — | Send a cross-envelope message automatically (E0 parcels or direct stream) |
| `transmit-messages` | — | — | Drain queued messages into transport frames for radio/transport delivery |
| `ingest-message-frames` | — | — | Ingest inbound frames for reassembly, local delivery, and relay forwarding |
| `radio status` | — | — | External RNode/KISS radio modem status, counters, and diagnostics detail |
| `doctor` | optional `--repair` | `--repair` requires `--confirm` | Inspect or repair journaled network state |
| `peers` | — | — | Peer summary from node status |
| `requests` | — | — | List pending capability delegations |
| `revoke-delegation` | `DELEGATION_ID`, optional `--idempotency-key KEY` | `--confirm` | Revoke one pending delegation immediately for future use |
| `leak-test` | — | — | Run resolver/route/kill-switch leak checks |
| `transfers`, `sites`, `media`, `plugins` | — | — | List workloads filtered by kind |
| `network` | — | — | Network/routing/VPN config with provenance and peer summary |
| `workloads` | — | — | List all supervised workloads |
| `workload-action` (or `workloads action`) | `WORKLOAD_ID ACTION` (`start`, `stop`, `restart`), optional `--idempotency-key KEY` | `--confirm` | Supervised workload lifecycle action |
| `operation` | `OPERATION_ID` | — | Fetch an operation handle |
| `emergency-stop` | `--reason TEXT`, optional `--idempotency-key KEY` | `--confirm` | Idempotent abort/teardown/restore/queue-clear |
| `logs` (alias `log-tail`) | `--max-lines N` (default 100, non-zero; API clamps to 1000), `--follow`, optional `--follow-polls N` | — | Bounded log tail; follow polls every 200 ms |
| `events` (alias `subscribe`) | `--after-sequence N` (default 0) | — | Buffered push events after sequence |
| `diagnostics` | — | — | Service/subsystem/metrics/qlog/update diagnostics snapshot |
| `support-bundle prepare` | — | — | Redacted bundle preview with digest and redaction counts |
| `support-bundle write` | `--reviewer NAME`, `--expected-digest HEX`, optional `--idempotency-key KEY` | `--confirm` | Write reviewed bundle under `<state-dir>/support-bundles/` |
| `update plan` | `--manifest PATH` or `--manifest-url URL` | — | Verify signed release manifest and show plan/diff/current release |
| `update apply` | `--manifest PATH` or `--manifest-url URL`; `--artifact PATH` or `--artifact-url URL`; optional `--idempotency-key KEY` | `--confirm` | Apply reviewed update through A/B slots with health check/rollback |
| `completion` | `bash`, `zsh`, `fish`, or `powershell` | — | Emit shell completion script |
| `help` | — | — | Show usage |

Mutation safety: `config apply`, `update apply`, `support-bundle write`,
`workload-action`, `emergency-stop`, `doctor --repair`, and
`revoke-delegation` require `--confirm` or `--yes`. Raw tokens, session chains,
and keys are never displayed.

### Examples

```sh
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop config plan \
  --expected-generation 0 --patch change.toml --json
netctl --state-dir "$STATE" --role desktop config apply \
  --expected-generation 0 --patch change.toml --confirm

netctl --state-dir "$STATE" --role desktop update plan \
  --manifest dist/signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update plan \
  --manifest-url http://127.0.0.1:8080/signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update apply \
  --manifest dist/signed-manifest.json \
  --artifact dist/quantlinks.tar.gz --confirm

netctl --state-dir "$STATE" --role desktop diagnostics --json
netctl --state-dir "$STATE" --role desktop support-bundle prepare --json
netctl --state-dir "$STATE" --role desktop support-bundle write \
  --reviewer alice --expected-digest DIGEST --confirm

netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop workload-action control-plane restart --confirm
netctl --state-dir "$STATE" --role desktop logs --follow --max-lines 200
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop doctor --repair --confirm
netctl --state-dir "$STATE" --role desktop emergency-stop --reason "operator" --confirm
```

## `netd`

```text
netd [--headless] [--web --web-port N] [--role ROLE] [--state-dir DIR]
     [--socket NAME] [--session-file PATH] [--once]
     [--doctor [--repair]] [--time-unix SECS] [--otlp-endpoint URL]
     [--policy-bundle PATH]... [--update-trust-root PATH]
     [--update-channel stable|beta|nightly] [--update-source URL]
```

- Defaults: `--role headless-relay`, `--state-dir quantlinks-state`, web mode
  disabled, web port `9443`, update channel `stable`.
- `--role`: `desktop`, `headless-relay`, `field-relay`, `appliance`, `ci`.
- `--policy-bundle PATH` is repeatable and verifies/merges signed deployment
  policy bundles (including signed spectrum policy for field/E0 operation).
  Files must be regular JSON bundles ≤1,048,576 bytes with valid signatures.
- `--web --web-port N`: explicit loopback web admin opt-in on `127.0.0.1:N`.
- `--doctor [--repair]`: inspect or repair journaled host-network state; repair
  mutates host state only after review and requires `--confirm` through
  `netctl doctor --repair`.
- `--session-file PATH`: override the user-private credential output path
  (default `<state-dir>/netd-session.json`).
- `--otlp-endpoint URL`: opt-in OTLP/HTTP export; disabled when omitted.
- `--update-trust-root PATH`, `--update-channel CHANNEL`: enable the live
  signed-update control plane using a public trust-root JSON document.
- `--update-source URL`: allowlisted `http://` base URL for remote manifest and
  artifact fetch; requires `--update-trust-root`.
- `--once`: run one authenticated local status request and exit.
- `--time-unix SECS`: inject deterministic Unix time for tests.

## Dedicated role entrypoints

All accept `--state-dir DIR` (default `quantlinks-role-state`), `--socket NAME`,
`--session-file PATH`, `--web-port N`, `--gateway-port N`, `--policy-bundle PATH`
(repeatable), `--otlp-endpoint URL`, `--time-unix SECS`, `--update-trust-root PATH`,
`--update-channel stable|beta|nightly`, `--update-source URL`, `--smoke`
(alias `--check`), and `--help`. `--gateway-port` defaults to `9443` (UDP).

| Binary | Node role | Service asset |
| --- | --- | --- |
| `quantlinks-transport` | `headless-relay` (peer transport) | `packaging/systemd/quantlinks-transport.service` |
| `quantlinks-relay` | `headless-relay` (relay/forwarding) | `packaging/systemd/quantlinks-relay.service` |
| `quantlinks-gateway` | `desktop` (gateway + web admin) | `packaging/systemd/quantlinks-gateway.service` |
| `quantlinks-bootstrap` | `headless-relay` (bootstrap/DHT) | `packaging/systemd/quantlinks-bootstrap.service` |
| `quantlinks-propagation` | `field-relay` (E0 custody) | `packaging/systemd/quantlinks-propagation.service` |
| `quantlinks-identity` | utility (identity/recovery) | `packaging/identity/quantlinks-identity.sh` |
| `quantlinks-update-server` | utility (local HTTP/static manifest server) | `packaging/systemd/quantlinks-update-server.service` |
| `quantlinks-telemetry-collector` | utility (opt-in redacted collector) | `packaging/systemd/quantlinks-telemetry-collector.service` |

`--smoke` performs a bounded zero-account readiness check and prints JSON.
Field relay / E0 operation requires a signed spectrum policy bundle to
transmit. Identity tooling never prints private key material.

## `net-release`

```text
net-release sbom [--output PATH] [--metadata PATH]
net-release manifest --artifact PATH --sbom PATH --release-id ID \
  --counter N --channel CHANNEL --output PATH
net-release signing-bytes --manifest PATH --output PATH
net-release assemble-signed --manifest PATH --ml-dsa-signature PATH \
  --stateful-scheme lms_sha256|xmss_sha256_h10 \
  --stateful-signature PATH [--trust-root PATH] --output PATH
net-release verify --signed PATH --trust-root PATH --artifact PATH \
  [--sbom PATH] [--channel CHANNEL]
net-release trust-root --ml-dsa-key-hex-file PATH \
  [--lms-key-hex-file PATH] [--xmss-key-hex-file PATH] [--output PATH]
```

Channels: `stable`, `beta`, `nightly`. No private key material is accepted or
generated; one-time stateful signing indexes stay offline/in an HSM. See
[update-signing.md](update-signing.md) and
[release-engineering.md](release-engineering.md).

## `quantlinks-docs`

```text
quantlinks-docs references --root PATH [--write|--check]
quantlinks-docs build --root PATH --output PATH [--write|--check]
```

Generates/validates API/config references and builds or checks the localized
static docs site. Choose either `--write` or `--check`.

## `quantlinks-verify`

```text
quantlinks-verify conformance [--vectors DIR]
```

Validates published v1 role and v2 service-boundary vectors (default
`docs/vectors`) and prints a JSON report; mismatches exit non-zero.

## `quantlinks-update-server`

```text
quantlinks-update-server [--root DIR] [--listen ADDR:PORT] [--once] [--smoke] [--help]
```

Defaults: root `dist/update`, listen `127.0.0.1:8080`. Serves regular files
under root only; requires an operator TLS reverse proxy for public HTTPS; no
signing keys. Exposes `/healthz` and `/metrics`.

## `quantlinks-telemetry-collector`

```text
quantlinks-telemetry-collector [--listen ADDR:PORT] [--max-body-bytes N]
  [--once] [--smoke] [--help]
```

Defaults: listen `127.0.0.1:4318`, body limit 1 MiB. Accepts opt-in OTLP/HTTP
JSON, defensively redacts payloads, and never enables telemetry itself.
Exposes `/healthz` and `/metrics`.

## Desktop and packaging helpers

- `quantlinks-desktop` — Tauri v2 shell; `--state-dir`, `--role`, `--session-file`,
  repeatable `--diagnostics-url NAME=URL`, `--diagnostics-smoke`; `--help`/`--version`
  work without a window.
- `scripts/release/build-desktop.sh` — locked Tauri build against the shipped
  frontend bundle.
- `scripts/release/live-e2e.sh` — Playwright Chromium E2E against real loopback
  `netd --web`.
- `scripts/dev.sh` — build/run the current development branch using isolated
  `.dev/` state; commands `build`, `run`, `desktop`, `stop`, `clean`
  (`--dry-run`, `--all`).
- `scripts/lint.sh` — gates `all`, `rust`, `ast-grep`, `semgrep`, `deny`,
  `typos`, `secrets`, `assets`, `whitepaper`, `docs`, `policy`, `kani`, `ui`,
  `shell`, `live-e2e`.
- `scripts/release/notarize-macos.sh` — notarytool submit/wait/staple for
  `.app`/`.zip`/`.dmg`/`.pkg` (raw tarballs rejected).
- `scripts/release/verify-reproducible.sh` — rebuilds selected packages twice
  with deterministic flags and compares SHA-384 hashes; desktop builds require
  the frontend bundle and Tauri Linux system dependencies.
- Other release/verify scripts are documented in
  [release-engineering.md](release-engineering.md) and [programs.md](programs.md).
