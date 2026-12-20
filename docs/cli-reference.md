# CLI reference

This page summarizes the installed command-line entrypoints. `netctl` and
`netd --help`/`netctl help` are the authoritative source for exact flags in a
given build.

## `netctl`

Thin unprivileged client over the local `net-api`. Global options:

```text
netctl [GLOBAL OPTIONS] <COMMAND> [OPTIONS]

--socket NAME            local socket/Named Pipe endpoint
--session-file PATH      user-only netd session credential file
--state-dir DIR          state directory for defaults
--role ROLE              default role for socket/session defaults
--json                   emit JSON output
--confirm | --yes        explicitly confirm destructive actions
-h, --help               show help
```

Commands include status, config plan/apply/explain, update plan/apply,
diagnostics, support-bundle prepare/write, policy/crypto status, workloads and
workload actions, doctor inspect/repair, logs (including follow), events, peers,
network, plan/operation output, emergency stop, and shell completion
(`netctl completion bash|zsh|fish|powershell`). Use `netctl <command> --help`
for command-specific options.

Mutation safety: `config apply`, `update apply`, `support-bundle write`,
`workload-action`, `emergency-stop`, and `doctor --repair` require `--confirm`
after reviewing the plan or preview.

Examples:

```sh
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop config plan --patch change.toml --json
netctl --state-dir "$STATE" --role desktop config apply --patch change.toml --confirm
netctl --state-dir "$STATE" --role desktop update plan --manifest dist/signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update plan --manifest-url http://127.0.0.1:8080/signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update apply --manifest dist/signed-manifest.json --artifact dist/quantlinks.tar.gz --confirm
netctl --state-dir "$STATE" --role desktop diagnostics --json
netctl --state-dir "$STATE" --role desktop support-bundle prepare --json
netctl --state-dir "$STATE" --role desktop support-bundle write --reviewer alice --expected-digest DIGEST --confirm
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop logs --follow --max-lines 200
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop doctor --repair --confirm
netctl --state-dir "$STATE" --role desktop emergency-stop --confirm
```

## `netd`

```text
netd [--headless] [--web --web-port N] [--role ROLE] [--state-dir DIR]
     [--socket NAME] [--session-file PATH] [--once] [--doctor --repair]
     [--time-unix SECS] [--otlp-endpoint URL]
     [--update-trust-root PATH] [--update-channel stable|beta|nightly]
```

- `--role`: `desktop`, `headless-relay`, `field-relay`, `appliance`, or `ci`.
- `--web --web-port N`: explicit loopback web admin opt-in.
- `--doctor [--repair]`: inspect or repair journaled host-network state.
- `--otlp-endpoint URL`: opt-in OTLP/HTTP export; disabled when omitted.
- `--update-trust-root PATH --update-channel CHANNEL`: enable the live signed
  update plan/apply control plane with the pinned `net-release trust-root` JSON
  document (channel defaults to `stable`).
- `--update-source URL`: allowlisted `http://` base URL for remote manifest and
  artifact fetch through the daemon update control plane.
- `diagnostics`: unified service, runtime, update, host/OS, and qlog snapshot
  (`netctl diagnostics --json`); `support-bundle prepare`/`write` expose the
  redacted review-before-write workflow.

## Dedicated role entrypoints

All support `--state-dir DIR`, `--socket NAME`, `--session-file PATH`,
`--web-port N`, `--gateway-port N`, `--policy-bundle PATH`,
`--otlp-endpoint URL`, `--time-unix SECS`, `--update-trust-root PATH`,
`--update-channel CHANNEL`, `--update-source URL`, `--smoke`, and `--help`:

| Binary | Role surface |
| --- | --- |
| `quantlinks-transport` | Transport peer role |
| `quantlinks-relay` | Relay/forwarding role |
| `quantlinks-gateway` | Gateway/web admin role |
| `quantlinks-bootstrap` | Bootstrap/DHT role |
| `quantlinks-propagation` | E0 parcel/custody propagation role |
| `quantlinks-identity` | Identity status/recovery helper (wrapper `packaging/identity/quantlinks-identity.sh`) |
| `quantlinks-update-server` | Local HTTP/static signed-manifest server (`--root DIR --listen ADDR:PORT --once --smoke --help`) |
| `quantlinks-telemetry-collector` | Opt-in redacted OTLP/HTTP JSON collector (`--listen ADDR:PORT --max-body-bytes N --once --smoke --help`) |

Use `--smoke` for zero-account readiness validation.

## `net-release`

```text
net-release sbom --output PATH [--metadata PATH] [--cargo-metadata]
net-release manifest --artifact PATH --sbom PATH --release-id ID   --counter N --channel CHANNEL --output PATH
net-release signing-bytes --manifest PATH --output PATH
net-release assemble-signed --manifest PATH --ml-dsa-signature PATH   --stateful-scheme lms_sha256|xmss_sha256_h10   --stateful-signature PATH --trust-root PATH --output PATH
net-release verify --signed PATH --trust-root PATH --artifact PATH   [--sbom PATH] [--channel CHANNEL]
net-release trust-root --ml-dsa-key-hex-file PATH [--lms-key-hex-file PATH]   [--xmss-key-hex-file PATH] --output PATH
```

## `quantlinks-docs`

```text
quantlinks-docs build --root PATH --output PATH [--write|--check]
quantlinks-docs references --root PATH [--write|--check]
```

Builds/validates the localized static docs site and generated API/config
references.

## `quantlinks-verify`

```text
quantlinks-verify conformance [--vectors DIR]
```

Validates all published v1 role vectors and v2 service-boundary vectors and
prints a JSON report. Exits non-zero on mismatches.

## Desktop and packaging helpers

- `quantlinks-desktop` — Tauri desktop shell; `--help` and `--version` work
  without opening a window.
- `scripts/release/build-desktop.sh` — locked Tauri build against the shipped
  frontend bundle.
- `scripts/release/live-e2e.sh` — Playwright Chromium E2E against real loopback
  `netd --web`.
- `scripts/dev.sh` — build/run the current development branch (workspace,
  frontend, or Tauri desktop) with `.dev/` state, and safely clean generated
  artifacts before committing.
- `scripts/release/notarize-macos.sh` — notarytool submit/wait/staple for
  `.app`/`.zip`/`.dmg`/`.pkg`.
