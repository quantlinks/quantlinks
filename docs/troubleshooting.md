# Troubleshooting

Start with read-only diagnostics before changing host state. See
[cli-reference.md](cli-reference.md) for exact flags and
[observability-guide.md](observability-guide.md) for telemetry/support
workflow.

## First-line diagnostics

```sh
netd --help
netctl help
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop logs --max-lines 200
netctl --state-dir "$STATE" --role desktop events --after-sequence 0
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop policy explain
netctl --state-dir "$STATE" --role desktop crypto status
netctl --state-dir "$STATE" --role desktop diagnostics --json
```

Support bundles are redacted by default and must be reviewed before export.
Never paste session files, raw tokens, private keys, or plaintext payloads into
issues/tickets. The session file is user-private (`0600`) and authenticates local
clients; the UI never displays raw tokens.

## Daemon does not start or clients get auth errors

- Confirm `netd` is running with the expected `--state-dir`, `--role`,
  `--socket`, and `--session-file`. Mismatched state directories or stale
  session files cause authorization failures; restart `netd` to issue a fresh
  per-launch token.
- Stale `netd.lock` files from crashes/SIGTERM are recovered using OS advisory
  locks; stale Unix IPC sockets with no live listener are removed on bind.
  A duplicate process against a live daemon is still rejected with
  `AlreadyRunning`; stop the live instance instead of deleting files manually.
- `--web` is disabled by default; when enabled it binds loopback only and
  rejects missing/forged Host/Origin/token values and rejects cookies. Ensure
  the browser URL is the loopback origin matching `--web-port` and includes the
  per-launch token fragment from the printed/dev URL.
- `ci` role persists no identity; core roles require a node key. Keystore
  fallback under `<state-dir>/keystore-fallback/` may be in use when the OS
  keystore backend is unavailable. Check permissions on the state directory.
- Field/E0 nodes require a signed spectrum `PolicyBundle`; startup or transmit
  without one fails closed. Pass `--policy-bundle PATH` to `netd` or the role
  binary and confirm the JSON signature/version.

## Host route, resolver, or firewall problems

`netd` journals intended host state before applying and reconciles on start.
Inspect first:

```sh
netd --doctor
netctl --state-dir "$STATE" --role headless-relay doctor --json
```

Then repair only after review:

```sh
netd --doctor --repair
netctl --state-dir "$STATE" --role headless-relay doctor --repair --confirm
```

Follow [runbooks/orphaned-route-recovery.md](runbooks/orphaned-route-recovery.md).
On Linux the service needs `CAP_NET_ADMIN` (not full root); on Windows verify
the architecture-matched `wintun.dll` and `quantlinks-netd` SCM service; on
macOS use the LaunchDaemon through `SMAppService`. Route prefixes must be valid
IPv4/IPv6 CIDRs; malformed, whitespace, control-character, or injection-like
strings fail before any OS command runs.

## Policy or config apply fails

- `config apply` requires `--confirm`, matching `--expected-generation`, and a
  fresh plan; re-run `config plan --expected-generation N --patch file.toml
  --json` (`--desired` inline TOML also accepted; `--patch` aliases `--file`).
- Unknown keys and invalid bounds fail validation; check
  [settings-reference.md](settings-reference.md) and the generated
  [config-reference.md](config-reference.md) for allowed values/ranges.
- Child policy/config layers cannot loosen parent restrictions; check the error
  for the loosened key and `config explain --json` provenance.
- In the UI, editing the Network draft after planning invalidates the plan;
  click **Plan configuration** again before checking confirmation and applying.
  Settings only stages proposals to Network and never applies directly.
- `field-relay` refuses to transmit without a signed spectrum policy bundle;
  E0/constrained routing also requires non-zero spectrum duty cycle.
- `emergency-stop` is idempotent and completes even with an empty transmit
  queue; it aborts transfers/tunnels/plugins and restores host network state
  while preserving identity and regulatory ledgers.

## Control-plane UI issues

- Settings forms come from `docs/config-schema.json`; if the UI build reports a
  missing schema or stale generated content, run
  `cargo run --locked -p net-release --bin quantlinks-docs -- references --root . --write`
  then rebuild the frontend (`cd crates/net-ui/web && npm ci && npm run build`).
- Connect preset apply and Network kill-switch changes require Plan, review,
  confirmation checkbox, and Apply; a missing apply button means no fresh plan
  is present.
- Support-bundle write requires prepare preview, reviewer id, matching digest,
  and confirmation; update apply requires a fresh plan and explicit confirm.
- Raw tokens/key material are never displayed; developer disclosure only shows
  encodings/CIDs/byte ranges.

## Conformance or release verification fails

```sh
quantlinks-verify conformance --vectors docs/vectors
./scripts/verify/supply-chain-review.sh
./scripts/lint.sh all
```

- Vector failures print the role/id expectation mismatch; ensure schema/spec
  `quantlinks-conformance-v2` includes `schema-v2.json` and CC-BY-4.0 license.
- `verify-reproducible.sh` requires `crates/net-ui/web/dist/index.html` when
  desktop is included; build the frontend first. Desktop reproducibility also
  requires Linux Tauri dependencies (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`); the scheduled
  reproducible job installs them before verification, and workflow preflight
  checks this prerequisite. Failed builds print captured logs.
- Long-fuzz builds use workspace lints plus fuzz debug flags; run
  `./scripts/verify/fuzz-smoke.sh`, which checks debug and release-profile fuzz
  bins.

## Release signing and update issues

- `net-release verify` failures indicate signature, channel, counter, artifact
  hash, delta base/target, or SBOM mismatch; never bypass them.
- `netctl update plan`/`update apply` use the same verifier: replay/rollback
  counters are rejected, wrong channels or tampered manifests fail before any
  slot write, and artifact digests must match the signed manifest. Configure
  the daemon with `--update-trust-root PATH --update-channel CHANNEL`; without
  it update RPCs return `update control plane is not configured`.
- Keep `<state-dir>/update/` persistent (`slots/`, `counter.json`, user-private
  `state-key.bin`). Deleting or replacing the counter/key breaks anti-rollback
  continuity; restore from backup or re-enroll deliberately.
- `update apply` requires `--confirm` and an admin session; artifacts are
  bounded regular files (64 MiB maximum) readable by the daemon, allowlisted
  source URLs, or small inline API payloads. Review `update plan --json` first.
- `netctl diagnostics --json` reports unified metrics/subsystems/OS host
  metrics; the Diagnostics surface aggregates daemon, shell, and optional
  service probes. `quantlinks-update-server` and
  `quantlinks-telemetry-collector` expose `/healthz` and `/metrics`.
- Support bundles require `support-bundle prepare`, digest verification via
  `support-bundle write --expected-digest`, a reviewer, and `--confirm`; output
  lands under `<state-dir>/support-bundles/`.
- Full-suite app interoperability runs locally with
  `./scripts/verify/system-integration.sh` and in CI on the Linux PR gate plus
  scheduled Ubuntu/macOS/Windows matrix; failure artifacts capture logs,
  diagnostics JSON, and the support bundle.
- Stateful LMS/XMSS indexes are one-time; crashes burn rather than reuse leaves.
  Keep offline key-index state durable and backed up per
  [update-signing.md](update-signing.md).
- The reference `quantlinks-update-server` serves local HTTP/static files only;
  use an operator TLS reverse proxy for HTTPS and never place signing keys on it.

## Telemetry and privacy

- Telemetry is disabled by default. If enabled, check the configured OTLP
  endpoint and collector; the reference collector unit only starts when
  `/etc/quantlinks/telemetry-enabled` exists and defensively redacts payloads.
- If a support bundle or log contains unexpected secret material, stop export,
  rotate affected credentials per [runbooks/identity-rotation.md](runbooks/identity-rotation.md),
  and follow [runbooks/incident-response.md](runbooks/incident-response.md).
- See [limits.md](limits.md) for hard caps and [threat-model.md](threat-model.md)
  for residual risks; vulnerability reporting is in the
  [security policy](../SECURITY.md).

## Platform packaging issues

- Linux `.deb`/`.rpm` builds require `dpkg-deb`/`rpmbuild`; release builds set
  `REQUIRE_NATIVE_PACKAGES=1` so missing tools fail closed.
- macOS notarization requires `.app`/`.zip`/`.dmg`/`.pkg` containers (raw
  `.tar.gz` is rejected) and operator signing credentials; unsigned smoke builds
  are ad-hoc signed only.
- Windows builds need MSVC, NASM (aws-lc-rs), NSIS, and a Wintun DLL whose PE
  machine matches `netd.exe`; the release builder validates both.
- GitHub Pages/docs: regenerate with
  `cargo run --locked -p net-release --bin quantlinks-docs -- references --root . --write`
  and `... quantlinks-docs -- build --root . --output docs/site --write`, then
  validate with `./scripts/lint.sh docs`. Workflow preflight
  (`python3 scripts/verify/check-workflows.py`) checks local workflow scripts,
  frontend prerequisites, Tauri Linux dependencies for desktop reproducibility,
  and Pages deployment configuration.

## Radio modem troubleshooting

- Run `netctl radio status` and `netctl diagnostics` to inspect the `radio`
  subsystem detail and counters (`tx_frames`, `rx_frames`, `tx_errors`,
  `rx_queue`, `rx_dropped`).
- Device permission, busy-port, detect timeout, KISS parameter mismatch, and
  signed spectrum policy refusals are covered in the
  [LoRa radio hardware guide](radio-hardware.md#troubleshooting).
- If `netctl radio status` reports `air-interface hardware feature not
  enabled`, rebuild with `--features node-daemon/hardware` or use a release
  package.
