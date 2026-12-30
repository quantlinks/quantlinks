# Programs and tooling

This page lists the programs and workspace tooling, their purpose, defaults,
and important restrictions. Exact flag syntax is also summarized in
[cli-reference.md](cli-reference.md).

## `netd`

Privileged daemon and the single owner of identity keys, TUN devices, sockets,
routing policy, journals, and update slots.

```sh
netd [--headless] [--web --web-port N] [--role ROLE] [--state-dir DIR]
     [--socket NAME] [--session-file PATH] [--once] [--doctor [--repair]]
     [--time-unix SECS] [--otlp-endpoint URL] [--policy-bundle PATH]...
     [--update-trust-root PATH] [--update-channel stable|beta|nightly]
     [--update-source URL]
```

- Defaults: role `headless-relay`, state directory `quantlinks-state`, web
  disabled, web port `9443`, update channel `stable`.
- `--role` accepts `desktop`, `headless-relay`, `field-relay`, `appliance`, or
  `ci`. Field relay config defaults to the Field preset and constrained-parcel
  routing and refuses to transmit without a signed spectrum policy bundle.
- `--policy-bundle PATH` is repeatable. Each file must be a regular JSON
  `SignedPolicyBundle` of at most 1,048,576 bytes with a valid ML-DSA-87
  signature; bundles are verified and merged restrictively before startup.
- `--web --web-port N` binds loopback `127.0.0.1:N` and serves the shared UI
  with strict CSP, Host/Origin/cookie/token checks. Web admin is disabled by
  default.
- `--doctor` inspects durable network-journal state; `--repair` repairs
  host-state leftovers and requires an operator decision. `--once` runs one
  authenticated local status request and exits.
- `--update-trust-root` enables the signed update control plane; channel and
  source options are only valid with a trust root. `--update-source` is the
  allowlisted HTTP base URL for remote manifests/artifacts.
- State under the state directory includes `config.toml`, optional signed
  `policy.json`, optional `session-override.toml`, `netd-session.json`,
  `netd.lock`, `network-journal.json`, update state, support bundles, and
  durable workload stores (see [operator-guide.md](operator-guide.md)).
- Stale advisory file locks and stale Unix sockets are recovered safely; a
  live daemon still blocks a duplicate instance.

## `netctl`

Thin unprivileged CLI over the daemon's local socket/Named Pipe API. Global
options may appear before or after the command: `--socket NAME`,
`--session-file PATH`, `--state-dir DIR`, `--role ROLE`, `--json`, and
`--confirm`/`--yes`. The default state directory is `quantlinks-state` and the
default role is `headless-relay`.

Command groups: `status`, `config explain|plan|apply`, `update plan|apply`,
`diagnostics`, `telemetry grant|revoke|ingest-status`,
`support-bundle prepare|write`,
`support-inbox invite|authorize-reader|revoke-reader|list-bundles|read-bundle|share|submit`,
`policy explain`, `crypto status`, `resilience explain`, `radio status`, `doctor`,
`peers`, `requests`, `revoke-delegation`, `enqueue-delegation`, `leak-test`,
`resource-transfer`, `workflow`, `fastpath-rendezvous`, `messages`, `mark-messages-read`, `send-message`,
`transmit-messages`, `ingest-message-frames`, `transfers`, `sites`, `media`,
`plugins`, `plugins install`, `network`, `dns status|update`, `workspace`,
`workspace contact|pause|resume`, `workspace profile save|delete`,
`workspace sync-exchange`, `workspace read-link`, `workspace extras`,
`workloads`, `workload-action` (or `workloads action`), `operation`,
`emergency-stop`, `logs [--follow]`, `events`, `completion bash|zsh|fish|powershell`,
and `help`.

- Mutating commands (`config apply`, `update apply`, `support-bundle write`,
  `telemetry grant`, `plugins install`, `workload-action`, `emergency-stop`,
  `doctor --repair`, `revoke-delegation`) require `--confirm` or `--yes`.
- `workflow OPERATION [--args JSON | --args-file PATH] [--payload-file PATH]
  [--out PATH] [--idempotency-key KEY]` invokes a named daemon workflow
  operation through the `WorkflowCall` RPC and prints its JSON result.
  Mutating operations get a generated idempotency key when none is given.
- Structured errors use exit codes: internal `1`, usage/confirmation `2`, connection or
  credentials `3`, API errors `4`, authorization `5`.
- Raw tokens, chains, and keys are never printed. `netctl` never elevates
  privileges.

## `quantlinks-access`

Owner CLI for third-party access, personal identities, and approvals. It pairs
applications, revokes grants, reviews pending operations, and manages delivery,
relay, and remote listener policy. Signing commands unlock a
passphrase-protected keystore; the node receives only public keys and signed
records. Every release package installs it beside `netd`. See
[cli-reference.md](cli-reference.md#quantlinks-access) for commands and
[access-protocol.md](access-protocol.md) for the protocol. The
[operator guide](operator-guide.md#connect-third-party-applications) walks
through setup.

## Dedicated role binaries

All accept `--state-dir DIR` (default `quantlinks-role-state`), `--socket NAME`,
`--session-file PATH`, `--web-port N`, `--gateway-port N`, `--policy-bundle PATH`
(repeatable), `--otlp-endpoint URL`, `--time-unix SECS`, `--update-trust-root PATH`,
`--update-channel CHANNEL`, `--update-source URL`, `--smoke` (alias
`--check`), and `--help`.

| Binary | Role | Notes |
| --- | --- | --- |
| `quantlinks-transport` | Transport peer (`headless-relay`) | Peer transport smoke/start |
| `quantlinks-relay` | Relay/forwarding (`headless-relay`) | NAT traversal/forwarding role |
| `quantlinks-gateway` | Gateway/web admin (`desktop`) | Binds HTTP/3 gateway (default UDP 9443) and desktop surfaces |
| `quantlinks-bootstrap` | Bootstrap/DHT (`headless-relay`) | Discovery bootstrap role |
| `quantlinks-propagation` | E0 propagation/custody (`field-relay`) | Requires signed spectrum policy to transmit |
| `quantlinks-identity` | Identity/recovery helper | Never prints private key material; `--smoke` verifies zero-account readiness |
| `quantlinks-update-server` | Local HTTP/static signed manifest server | Flags `--root DIR`, `--listen ADDR:PORT`, `--once`, `--smoke`, `--help`; defaults `dist/update` and `127.0.0.1:8080`; serves regular files only, no signing keys |
| `quantlinks-telemetry-collector` | Opt-in redacted OTLP/HTTP JSON collector | Flags `--listen ADDR:PORT`, `--max-body-bytes N`, `--once`, `--smoke`, `--help`; defaults `127.0.0.1:4318`; `/healthz` and `/metrics` |
| `quantlinks-telemetry-ingest` | Authenticated public telemetry ingest service | Flags `--listen ADDR:PORT`, `--window-ms N`, `--threshold N`, `--max-body-bytes N`, `--admin-token-file PATH`, `--once`, `--smoke`, `--help`; defaults loopback `127.0.0.1:4319` and 512 KiB bodies; bounded plain HTTP/1.1 with `/healthz`, `/v1/telemetry/submissions`, `/v1/telemetry/public/{window_start_ms}`, and admin enroll/enroll-unlinkable/revoke guarded by the admin token; bind loopback/private and terminate TLS at a reverse proxy |

`--smoke` runs a bounded zero-account readiness check and exits. Role service
assets are listed in [roles.md](roles.md).

## `quantlinks-policy-sign`

Offline deployment policy signing/verification helper (`net-policy`):

```text
quantlinks-policy-sign keygen --out PATH [--force]
quantlinks-policy-sign sign --input POLICY.json --key KEYFILE [--out SIGNED.json] [--force]
quantlinks-policy-sign sign --reference NAME --key KEYFILE [--out SIGNED.json] [--force]
quantlinks-policy-sign verify --input SIGNED.json [--issuer DID] [--json]
```

Reference bundles are `restricted-egress`, `high-duty-cycle`, and `deep-space`.
The tool is offline only: no daemon connection, sockets, telemetry, or state-dir
access. Key files are 32-byte hex seed files (mode `0600` on Unix); seed
material is never printed. This is software key custody, not HSM-backed
signing; production issuers may use `SignedPolicyBundle::sign` with an offline
or HSM signer.

## `net-release`

Release tooling for reproducible manifests and verification. It accepts only
public keys; private signing keys stay offline/HSM.

```sh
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

Channels are `stable`, `beta`, and `nightly`. Verification rejects tampered
manifests/artifacts, wrong channels, rollback counters, digest/SBOM mismatches,
and stateful signature failures. See [update-signing.md](update-signing.md)
and [release-engineering.md](release-engineering.md).

## `quantlinks-docs`

Documentation pipeline and validation:

```sh
quantlinks-docs references --root PATH [--write|--check]
quantlinks-docs build --root PATH --output PATH [--write|--check]
```

It generates `docs/api-reference.md`, `docs/config-reference.md`,
`docs/config-schema.json`, `docs/access-reference.md`, and
`docs/access-schema.json`; validates locales, policy classes, runbooks, and
in-app documentation anchors; and builds the localized static site.

## `quantlinks-verify`

```sh
quantlinks-verify conformance [--vectors DIR]
```

Validates published v1 role and v2 service-boundary vectors and prints a JSON
report. Default vector directory is `docs/vectors`; mismatches exit non-zero.
This is workspace verification tooling: the binary and `docs/vectors` are not
installed by release packages. From a source checkout run it with
`cargo run --locked -p quantlinks-net-verification --bin quantlinks-verify -- conformance --vectors docs/vectors`.

## `quantlinks-conformance`

```sh
quantlinks-conformance vectors FILE
quantlinks-conformance scenario NETD
```

Independent client for the access protocol. It checks published vectors or
runs the reference scenario against a `netd` binary on Unix. It is workspace
tooling and is not installed by release packages.

## `quantlinks-desktop`

Tauri v2 desktop shell embedding the shared frontend. It accepts `--state-dir`,
`--role` (default `desktop`), `--session-file`, repeatable
`--diagnostics-url name=http://host:port/path` for optional service probes, and
`--diagnostics-smoke` for a headless diagnostics check.
It registers `p2p://` links, tray connection-state icons and tooltips, and
system notifications; the renderer holds no keys or tokens. The shell reaches
the node through the local `netctl` API client and runs owner access commands
through `quantlinks-access`. It looks for that program in
`QUANTLINKS_ACCESS_BIN`, then beside its own executable, then on `PATH`. Release
builds bundle it as a Tauri sidecar. With no state flags it uses the
per-user data directory (`~/.local/share/quantlinks` on Linux,
`~/Library/Application Support/quantlinks` on macOS, `%LOCALAPPDATA%\quantlinks`
on Windows), reuses a reachable node, and otherwise starts the sibling
`netd --role desktop` for that directory until the shell exits. Explicit
`--state-dir`/`--role`/`--session-file` flags disable automatic startup and
connect only to the node you started. See [app-guide.md](app-guide.md) for
day-to-day UI use.

## Production packaging and verification scripts

- `packaging/linux/build-release.sh` — build the reproducible Linux tarball,
  `.deb`, and `.rpm` production packages with service units and docs.
- `packaging/macos/build-universal.sh` — build the universal
  `Quantlinks.app`, `.dmg`, and `.zip` release artifacts.
- `packaging/windows/build-release.ps1` — build the Windows MSVC payload and
  NSIS installer with Wintun validation.
- `scripts/release/build-desktop.sh`, `scripts/release/smoke-package.sh`,
  `scripts/release/verify-reproducible.sh` — release desktop build, package
  smoke checks, and reproducibility verification.
- `scripts/demo/two-node-message.sh` — run the self-contained two-node message
  walkthrough against installed or staged release binaries
  (`NETD_BIN`/`NETCTL_BIN` override).

## Contributor scripts

- `scripts/dev.sh` — contributor-only helper to build/run the current branch
  with isolated `.dev/` state; commands `build`, `run`, `desktop`, `stop`,
  `clean` (`--dry-run`, `--all`).
- `scripts/install-dev-tools.sh`, `scripts/install-dev-tools.ps1` — install
  pinned development dependencies on macOS/Linux/WSL/Git Bash or native Windows
  PowerShell (`--core`, `--lint`, `--all`, `--desktop`, `--verification`,
  `--dry-run`, `--yes`, `--no-hooks`; versions pinned in
  `scripts/dev-tools.env`).
- `scripts/check-dev-tools.sh` — check local development prerequisites with
  install hints (`--core`, `--lint`, `--all`, `--quiet`).
- `scripts/lint.sh` — gates `all`, `rust`, `ast-grep`, `semgrep`, `deny`,
  `typos`, `secrets`, `assets`, `whitepaper`, `docs`, `policy`, `kani`, `ui`,
  `shell`, `live-e2e`.
- `scripts/install-hooks.sh`, `scripts/check-dco.sh` — repository hooks and
  DCO sign-off checks.
- `scripts/release/` — release packaging, reproducible verification, desktop
  build, notarization, provenance/supply-chain generation, evidence and smoke
  checks, fork-rename export, and release cutting.
- `scripts/verify/` — property tests, fuzz smoke/long runs, sanitizers, Miri,
  TSan, Kani, netns/Linux integration, system integration, benchmarks,
  hardware measurements, workflow/docs/dependency preflight checks.

## Tooling restrictions

- Do not put private keys, tokens, session files, or plaintext data in CLI
  arguments, logs, issues, or support bundles.
- Signing tools are offline/HSM-only; CI receives no release private keys.
- Network-facing role binaries bind locally unless configured otherwise; the
  reference update server has no TLS and must sit behind an operator TLS proxy
  for public HTTPS.
- Release packages build `node-daemon` with the `hardware` feature for live
  USB-serial RNode/KISS radio attachment; source builds enable it with
  `--features quantlinks-node-daemon/hardware`. See the
  [LoRa radio hardware guide](radio-hardware.md) for board setup and
  `netctl radio status`.
- Hardware-dependent driver tests skip cleanly when hardware is absent;
  deterministic loopback tests cover framing paths.
