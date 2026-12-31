# CLI reference

This page summarizes every shipped command-line entrypoint. Use this reference
together with `netd --help` and `netctl help` for a given build. `netctl`
treats `--help` as a global flag that prints the command list; it does not
print per-command flag help. See [programs.md](programs.md) for per-program
purpose and restrictions.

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
| `mark-messages-read` | `--id ID` (repeatable; positional ids also accepted) | — | Mark listed inbound messages as read and queue read receipts |
| `send-message` | `--to DESTINATION`, `--body TEXT`, optional `--expires-in SECS` (positional destination/body also accepted) | — | Send a cross-envelope message automatically (E0 parcels or direct stream) |
| `transmit-messages` | optional `--now-ms N`, `--max-frames N` | — | Drain queued messages into transport frames for radio/transport delivery |
| `ingest-message-frames` | `--frames-json JSON` (default `[]`), optional `--now-ms N` | — | Ingest inbound frames for reassembly, local delivery, and relay forwarding |
| `radio status` | — | — | External RNode/KISS radio modem status, counters, and diagnostics detail |
| `telemetry grant` | `--private-export`, `--public-publish`, `--fields f1,f2`, `--expires-at-ms N`, `--step-up`, `--authorization-expires-at-ms N` | `--confirm` | Grant opt-in telemetry consent with owner step-up and expiry |
| `telemetry revoke` | — | — | Revoke telemetry consent immediately |
| `telemetry ingest-status` | — | — | Show embedded authenticated telemetry ingest status |
| `support-inbox list-bundles` | `--reader HEX` | — | List support-inbox bundles visible to an authorized reader |
| `support-inbox read-bundle` | `--reader HEX`, `--bundle HEX` | — | Read one bundle as an authorized agent (returns untrusted-content envelope) |
| `support-inbox invite` | `--recipient HEX`, `--code N`, `--ttl-seconds N` | — | Create a one-use expiring support-inbox invite |
| `support-inbox authorize-reader` | `--reader HEX`, `--scopes list,read[,respond,delete]`, `--ttl-seconds N` | — | Authorize or replace a scoped support-inbox reader |
| `support-inbox revoke-reader` | `--reader HEX` | — | Revoke a support-inbox reader immediately |
| `support-inbox share` | `--invite-file PATH`, `--recipient-kem HEX`, optional `--bundle-file PATH`, `--package-expires-at-ms N`, `--grant-expires-at-ms N`, `--now-ms N` | — | Seal and sign a reviewed bundle for private sharing |
| `support-inbox submit` | `--message-file PATH`, optional `--now-ms N` | — | Verify and admit a signed support submission into the local inbox |
| `doctor` | optional `--repair` | `--repair` requires `--confirm` | Inspect or repair journaled network state |
| `peers` | — | — | Peer summary from node status |
| `requests` | — | — | List pending capability delegations |
| `revoke-delegation` | `DELEGATION_ID`, optional `--idempotency-key KEY` | `--confirm` | Revoke one pending delegation immediately for future use |
| `enqueue-delegation` | `--record-file JSON` | — | Enqueue one pending delegation effect preview |
| `resource-transfer` | `--to HEX`, `--data TEXT` or `--data-file PATH` | — | Start an outbound constrained resource transfer |
| `workflow` | `OPERATION`, optional `--args JSON` or `--args-file PATH`, `--payload-file PATH`, `--out PATH`, `--idempotency-key KEY` | — | Invoke a named daemon workflow operation |
| `fastpath-rendezvous` | `begin --session HEX --candidate ADDR... --relay ADDR` or `apply --session HEX --message-file PATH --confirm-candidate ADDR --local-bind ADDR --probe-timeout-ms N` | — | Begin or apply a direct-versus-relay fast-path rendezvous exchange |
| `leak-test` | — | — | Run resolver/route/kill-switch leak checks |
| `transfers`, `sites`, `media`, `plugins` | — | — | List workloads filtered by kind |
| `plugins install` | `--manifest FILE`, `--wasm FILE`, `--token-chain HEX` (repeatable), optional `--idempotency-key KEY` | `--confirm` | Install and start a signed plugin from manifest, wasm, and token-chain files |
| `dns status` | — | — | Show DNS stub status and blocklist sizes |
| `dns update` | `--blocklist TEXT`, `--allowlist TEXT`, optional `--idempotency-key KEY` | — | Validate and persist DNS blocklist/allowlist rules |
| `workspace` | — | — | Show stored contacts, saved profiles, and pause intent |
| `workspace contact` | `ACTION PEER` (`upsert`, `verify`, `unverify`, `block`, `unblock`, `remove`), optional `--petname TEXT`, `--claimed-name TEXT`, `--idempotency-key KEY` | — | Upsert, verify, block, or remove a stored contact preference |
| `workspace profile save` | `NAME`, `--toml TEXT`, optional `--description TEXT`, `--idempotency-key KEY` | — | Save or replace a validated connection profile |
| `network` | — | — | Network/routing/VPN config with provenance and peer summary |
| `workloads` | — | — | List all supervised workloads |
| `workload-action` (or `workloads action`) | `WORKLOAD_ID ACTION` (`start`, `stop`, `restart`), optional `--idempotency-key KEY` | `--confirm` | Supervised workload lifecycle action (read-only UI workloads tables; use CLI for lifecycle changes) |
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

Direct control-plane commands also include `workspace profile delete`,
`workspace pause|resume`, `workspace sync-exchange`, `workspace read-link`,
`workspace extras`, `support-inbox share|submit`, `enqueue-delegation`,
`resource-transfer`, `workflow`, and `fastpath-rendezvous`. See `netctl help`
for the command list.

`netctl workflow` calls the generic `WorkflowCall` RPC. Operations are dotted
names such as `system.status`. An operation whose final segment is `list`,
`get`, `status`, `snapshot`, `read`, `poll`, or `preview` is read-only and uses
the `session:read` chain. Every other operation uses `session:config` and an
idempotency key, which `netctl` generates when `--idempotency-key` is omitted.
Pass an explicit key to retry a mutation safely. Arguments default to `{}` and
are limited to 1 MiB; `--payload-file` is limited to 16 MiB. The command prints
the result JSON and writes any response payload to `--out`, or reports its
length. With `--json`, the output is an object with `result`, `payload_bytes`,
and `out` when a destination was given.

Mutation safety: `config apply`, `update apply`, `support-bundle write`,
`workload-action`, `emergency-stop`, `doctor --repair`, `revoke-delegation`,
`telemetry grant`, and `plugins install` require `--confirm` or `--yes`. Raw
tokens, session chains, and keys are never displayed.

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

netctl --state-dir "$STATE" --role desktop send-message \
  --to moon --body "hello from the desktop" --expires-in 3600 --json
netctl --state-dir "$STATE" --role desktop messages --json
netctl --state-dir "$STATE" --role desktop mark-messages-read --id msg-001 --json
netctl --state-dir "$STATE" --role desktop radio status --json

netctl --state-dir "$STATE" --role desktop --confirm telemetry grant \
  --private-export --public-publish \
  --fields protocol_version,platform_family \
  --expires-at-ms 1800000000000 --step-up \
  --authorization-expires-at-ms 1800000000000
netctl --state-dir "$STATE" --role desktop telemetry revoke

netctl --state-dir "$STATE" --role desktop support-inbox invite \
  --recipient <READER_HEX> --code 123456 --ttl-seconds 86400
netctl --state-dir "$STATE" --role desktop support-inbox authorize-reader \
  --reader <READER_HEX> --scopes list,read --ttl-seconds 86400
netctl --state-dir "$STATE" --role desktop support-inbox list-bundles \
  --reader <READER_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox read-bundle \
  --reader <READER_HEX> --bundle <BUNDLE_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox revoke-reader \
  --reader <READER_HEX>
netctl --state-dir "$STATE" --role desktop support-inbox share \
  --invite-file invite.hex --recipient-kem <KEM_PUBLIC_KEY_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox submit \
  --message-file message.hex --json
netctl --state-dir "$STATE" --role desktop enqueue-delegation \
  --record-file delegation.json --json
netctl --state-dir "$STATE" --role desktop resource-transfer \
  --to <ENDPOINT_HEX> --data "resource bytes" --json
netctl --state-dir "$STATE" --role desktop workflow system.status --json
netctl --state-dir "$STATE" --role desktop workflow system.snapshot \
  --args '{}' --json
netctl --state-dir "$STATE" --role desktop fastpath-rendezvous begin \
  --candidate 127.0.0.1:4444 --relay 127.0.0.1:4444 --json
netctl --state-dir "$STATE" --role desktop workspace contact upsert <PEER> \
  --petname alice
netctl --state-dir "$STATE" --role desktop workspace profile save Travel \
  --toml "$(cat travel.toml)"
netctl --state-dir "$STATE" --role desktop dns update \
  --blocklist "ads.example" --allowlist "cdn.example"
netctl --state-dir "$STATE" --role desktop --confirm plugins install \
  --manifest plugin.toml --wasm plugin.wasm --token-chain <HEX>
```

## `quantlinks-access`

```text
quantlinks-access <command> --state-dir DIR [options]
  init --passphrase-file FILE
  status
  pending
  approve <pending-hex> --passphrase-file FILE --grant CAP:KIND[:RESOURCE]... [--days N]
  deny <pending-hex>
  grants
  revoke <grant-id> --passphrase-file FILE
  revoke-client <client-id> --passphrase-file FILE
  invite <endpoint> --passphrase-file FILE [--seconds N] [--out FILE]
  invitations
  enroll-service <mailbox> --passphrase-file FILE [--out FILE]
  services
  publish-directory <mailbox> <file> [--passphrase-file FILE]
  delivery
  settings
  ingress-set <policy.json> --passphrase-file FILE
  remote-status
Personal identity (keys stay in --home DIR on your own device; output is JSON)
  identity-init <device-id> --home DIR --passphrase-file FILE [--mailbox NAME] [--host ENDPOINT | --state-dir DIR] [--days N]
  identity-show --home DIR
  device-request <device-id> --home DIR --passphrase-file FILE [--out FILE] [--node]
  device-inspect <request>
  device-enroll <request> --fingerprint SHOWN-ON-DEVICE --home DIR --passphrase-file FILE [--allow-node] [--days N]
  device-remove <device-id> --home DIR --passphrase-file FILE
  device-recover [<request> --fingerprint F] --acknowledge-prior-content --home DIR --passphrase-file FILE [--after-version N]
  identity-publish --home DIR [--days N --mailbox NAME --host ENDPOINT --passphrase-file FILE to reissue] [--out FILE] [--state-dir DIR [--owner-passphrase-file FILE] [--attach]]
  directories --state-dir DIR
Headless administration
  offline-init <owner.pub> --owner-dir DIR --passphrase-file FILE   (owner device)
  trust-owner <owner.pub> --state-dir DIR                         (node)
  admin-export <export> --state-dir DIR                           (node)
  offline-sign --owner-dir DIR --export FILE --bundle FILE -- <command> [args]
  admin-submit <bundle> --state-dir DIR                           (node)
Owner approvals and relay policy
  pending-operations                       exact values awaiting review
  approve-operation <id> --digest REVIEWED --passphrase-file FILE
  deny-operation <id> --digest REVIEWED --passphrase-file FILE
  presence-set <policy.json> --passphrase-file FILE   {enrollment, grant_requests, invitation_requests}
  relay-set <policy.json> --passphrase-file FILE      {endpoints, peers}
  remote-enable <addr> --passphrase-file FILE
  remote-disable --passphrase-file FILE
```

Owner access CLI. `--grant` takes a capability and a resource kind from the
[access protocol](access-protocol.md), such as `object-list:mailbox:inbox`.
Omitting the resource covers the whole kind. `revoke-client` revokes every
active grant of one application. `--out` writes the invitation or service
record to a file that an application can open.

## `quantlinks-policy-sign`

```text
quantlinks-policy-sign keygen --out PATH [--force]
quantlinks-policy-sign sign --input POLICY.json --key KEYFILE [--out SIGNED.json] [--force]
quantlinks-policy-sign sign --reference NAME --key KEYFILE [--out SIGNED.json] [--force]
quantlinks-policy-sign verify --input SIGNED.json [--issuer DID] [--json]
```

Offline spectrum/deployment policy signer. Run on an issuer machine, never
through `netd`; key files are 32-byte hex seeds with mode `0600` on Unix.
See [policy.md](policy.md).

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
  Open `http://127.0.0.1:N/#token=<bearer_token>` using the user-private
  `<state-dir>/netd-session.json` token; the fragment token is consumed into
  memory and stripped from the URL. The
  [Using the app](app-guide.md#printing-the-web-admin-url) includes
  POSIX and PowerShell snippets that print the authenticated URL from the
  session file. See [app-guide.md](app-guide.md) for the UI walkthrough. The
  installed Linux package starts `netd` through the hardened
  `quantlinks-netd` systemd unit; macOS and Windows use the LaunchDaemon and
  `quantlinks-netd` SCM service installed with their packages.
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
| `quantlinks-telemetry-ingest` | utility (authenticated public telemetry ingest) | run manually behind loopback/TLS or an authenticated tunnel (no default service unit) |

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

Generates/validates API/config/access references and builds or checks the localized
static docs site. Choose either `--write` or `--check`.

## `quantlinks-verify`

```text
quantlinks-verify conformance [--vectors DIR]
```

Validates published v1 role and v2 service-boundary vectors (default
`docs/vectors`) and prints a JSON report; mismatches exit non-zero.

## `quantlinks-conformance`

```text
quantlinks-conformance vectors FILE
quantlinks-conformance scenario NETD
```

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

## `quantlinks-telemetry-ingest`

Authenticated public telemetry collector over bounded HTTP/1.1:

```text
quantlinks-telemetry-ingest [--listen ADDR:PORT] [--window-ms N]
  [--threshold N] [--max-body-bytes N] [--admin-token-file PATH]
  [--once] [--smoke] [--help]
```

Defaults: listen `127.0.0.1:4319`, body limit 512 KiB. Serves `GET /healthz`,
`POST /v1/telemetry/submissions` (signed `TelemetrySubmission` JSON),
`GET /v1/telemetry/public/{window_start_ms}` (threshold-suppressed aggregate),
and admin `POST /v1/admin/enroll`, `/v1/admin/enroll-unlinkable`, and
`/v1/admin/revoke` guarded by `x-quantlinks-admin-token` matching the 32-byte
hex token file. `/v1/admin/enroll-unlinkable` enrolls a rotating credential
that is not bound to the node identity key. Requests/bodies are bounded; the
service speaks plain HTTP/1.1. Bind loopback or a private network and
terminate TLS at a reviewed reverse proxy, or place ingest behind an
authenticated tunnel. See [observability-guide.md](observability-guide.md)
and [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md).

## Desktop and packaging helpers

- `quantlinks-desktop` — Tauri v2 shell; `--state-dir`, `--role`, `--session-file`,
  repeatable `--diagnostics-url NAME=URL`, `--diagnostics-smoke`; `--help`/`--version`
  work without a window.
- `scripts/release/build-desktop.sh [TARGET [TARGET_DIR [SIDECAR]]]` — locked
  Tauri build against the shipped frontend bundle. `SIDECAR` is a
  `quantlinks-access` binary to bundle.
- `scripts/release/live-e2e.sh` — Playwright Chromium E2E against real loopback
  `netd --web`.
- `scripts/dev.sh` — contributor development helper (not part of the installed
  production workflow): build/run the current branch using isolated `.dev/`
  state; commands `build`, `run`, `desktop`, `stop`, `clean` (`--dry-run`,
  `--all`).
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
