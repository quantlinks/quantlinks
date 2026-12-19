# Troubleshooting

Start with read-only diagnostics before changing host state.

## First-line diagnostics

```sh
netd --help
netctl help
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop logs --max-lines 200
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop policy explain
netctl --state-dir "$STATE" --role desktop crypto status
```

Support bundles are redacted by default and must be reviewed before export.
Never paste session files, raw tokens, private keys, or plaintext payloads into
issues/tickets. The session file is user-private (`0600`) and authenticates local
clients; the UI never displays raw tokens.

## Daemon does not start or clients get auth errors

- Confirm `netd` is running and using the expected `--state-dir`, `--role`,
  `--socket`, and `--session-file`.
- `netctl` loads the user-private session file; mismatched state directories or
  stale session files cause authorization failures. Restart `netd` to issue a
  fresh per-launch token.
- `--web` is disabled by default; when enabled it binds loopback only and
  rejects missing/forged Host/Origin/token values.
- Check instance lock conflicts (`netd.lock`) or another process using the same
  state directory.

## Host route, resolver, or firewall problems

`netd` journals intended host state before applying it and reconciles on start.
Inspect first:

```sh
netd --doctor
netctl doctor --json
```

Then repair only after review:

```sh
netd --doctor --repair
netctl doctor --repair --confirm
```

Follow `runbooks/orphaned-route-recovery.md`. On Linux the service needs
`CAP_NET_ADMIN` (not full root); on Windows verify the architecture-matched
`wintun.dll` and `quantlinks-netd` SCM service; on macOS use the LaunchDaemon
through `SMAppService`. Route prefixes must be valid IPv4/IPv6 CIDRs; malformed
or injection-like strings fail before any OS command runs.

## Policy or config apply fails

- `config apply` requires `--confirm`, matching `expected_generation`, and a
  fresh plan; re-run `config plan --json`.
- Child policy/config layers cannot loosen parent restrictions; check the
  error for the loosened key and `config explain --json` provenance.
- `field-relay` refuses to transmit without a signed spectrum policy bundle.
- `emergency-stop` is idempotent; use it to abort transfers/tunnels/plugins and
  restore host network state while preserving identity and ledgers.

## Conformance or release verification fails

```sh
quantlinks-verify conformance --vectors docs/vectors
./scripts/verify/supply-chain-review.sh
./scripts/lint.sh all
```

- Vector failures print the role/id expectation mismatch; ensure schema/spec
  `quantlinks-conformance-v2` includes `schema-v2.json` and CC-BY-4.0 license.
- `verify-reproducible.sh` requires `crates/net-ui/web/dist/index.html` when
  desktop is included; run `cd crates/net-ui/web && npm ci && npm run build`
  first. Failed builds now print their captured log.
- Long-fuzz builds use workspace lints plus fuzz debug flags; run
  `./scripts/verify/fuzz-smoke.sh`, which checks both debug and release-profile
  fuzz bins.

## Release signing and update issues

- `net-release verify` failures indicate signature, channel, counter, artifact
  hash, delta base/target, or SBOM mismatch; never bypass them.
- `netctl update plan`/`update apply` use the same verifier: replay/rollback
  counters are rejected, wrong channels or tampered manifests fail before any
  slot write, and artifact digests must match the signed manifest. Configure
  the daemon with `--update-trust-root PATH --update-channel CHANNEL`; without
  it the update RPCs return `update control plane is not configured`.
- Keep `<state-dir>/update/` persistent (`slots/`, `counter.json`, and
  user-private `state-key.bin`). Deleting or replacing the counter/key breaks
  anti-rollback continuity; restore from backup or re-enroll deliberately.
- `update apply` requires `--confirm` and an admin session; artifacts are
  bounded regular files (64 MiB maximum) readable by the daemon, allowlisted
  source URLs, or small inline API payloads. Review `update plan --json` before
  confirming.
- `netctl diagnostics --json` reports unified metrics/subsystems/OS host
  metrics; in the Tauri/web panel the Diagnostics surface aggregates daemon,
  shell, and optional service probes. `quantlinks-update-server` and
  `quantlinks-telemetry-collector` expose `/healthz` and `/metrics`.
- Support bundles require `support-bundle prepare`, digest verification via
  `support-bundle write --expected-digest`, a reviewer, and `--confirm`; output
  lands under `<state-dir>/support-bundles/`.
- Full-suite app interoperability runs locally with
  `./scripts/verify/system-integration.sh` and in CI on the Linux PR gate plus
  scheduled Ubuntu/macOS/Windows matrix; failure artifacts capture logs,
  diagnostics JSON, and the support bundle.
- Stateful LMS/XMSS indexes are one-time; crashes burn rather than reuse leaves.
  Keep offline key-index state durable and backed up per `update-signing.md`.
- The reference `quantlinks-update-server` serves local HTTP/static files only;
  use an operator TLS reverse proxy for HTTPS and never place signing keys on it.

## Telemetry and privacy

- Telemetry is disabled by default. If enabled, check the configured OTLP
  endpoint and collector; the reference collector unit only starts when
  `/etc/quantlinks/telemetry-enabled` exists and defensively redacts payloads.
- If a support bundle or log contains unexpected secret material, stop export,
  rotate affected credentials per `runbooks/identity-rotation.md`, and follow
  `runbooks/incident-response.md`.

## Platform packaging issues

- Linux `.deb`/`.rpm` builds require `dpkg-deb`/`rpmbuild`; release builds set
  `REQUIRE_NATIVE_PACKAGES=1` so missing tools fail closed.
- macOS notarization requires `.app`/`.zip`/`.dmg`/`.pkg` containers (raw
  `.tar.gz` is rejected) and operator signing credentials; unsigned smoke builds
  are ad-hoc signed only.
- Windows builds need MSVC, NASM (aws-lc-rs), NSIS, and a Wintun DLL whose PE
  machine matches `netd.exe`; the release builder validates both.
- GitHub Pages/docs: regenerate with
  `cargo run --locked -p net-release --bin quantlinks-docs -- build --root . --output docs/site --write`
  and validate with `./scripts/lint.sh docs`. Workflow preflight
  (`python3 scripts/verify/check-workflows.py`) checks local workflow scripts,
  frontend prerequisites, and Pages deployment configuration.
