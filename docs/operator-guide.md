# Operator guide

This guide covers running `netd`, dedicated role entrypoints, state layout,
configuration/policy, signed updates, observability, recovery, and release
operations. See [programs.md](programs.md) for every binary/script and
[roles.md](roles.md) for the role/surface matrix.

## Services and roles

`netd` is the single owner of identity keys, TUN devices, sockets, routing
policy, journals, and update slots. It never self-elevates; installation grants
only the minimal capability set (`CAP_NET_ADMIN` on Linux).

```sh
# Linux (systemd unit installed by package)
sudo systemctl enable --now quantlinks-netd
sudo systemctl status quantlinks-netd

# Direct headless invocation
netd --headless --role headless-relay --state-dir /var/lib/quantlinks

# Field E0 node (requires signed spectrum PolicyBundle)
netd --role field-relay --state-dir /var/lib/quantlinks-field \
  --policy-bundle /etc/quantlinks/spectrum-policy.json
```

Windows uses the `quantlinks-netd` SCM service installed by
`Install-NetdService.ps1`/NSIS; macOS uses the LaunchDaemon registered through
`SMAppService`. The daemon recovers stale advisory lock files and stale Unix
IPC sockets left by crashes/SIGTERM, while still rejecting a duplicate live
instance. Do not delete lock/socket files manually before restart; the daemon
recovers them safely.

### State directory layout

Under `--state-dir` (default `quantlinks-state`):

- `config.toml`, optional `policy.json`, `session-override.toml` — configuration
  layers.
- `netd-session.json` (or `--session-file`; role binaries default to
  `<role>-session.json`) — user-private (`0600`) per-launch bearer token and
  admin/read-only chains.
- `netd.lock` — advisory single-instance lock (removed on clean exit).
- `network-journal.json` — intended host-network state for crash recovery.
- `keystore-fallback/` — user-private encrypted keystore fallback when an OS
  keystore is unavailable.
- `update/` — A/B slots, signed counter, and user-private counter-signing seed
  (`state-key.bin`) when the update control plane is configured.
- `support-bundles/` — reviewed support bundles and manifests.
- Durable workload stores (site cache, blobs, sync room, custody, etc.) when
  state-dir-backed services are active.

Keep the state directory persistent and backed up; deleting update counter/key
or keystore fallback breaks anti-rollback or identity continuity.

### Dedicated role entrypoints

Every self-hostable role has a runnable entrypoint and smoke check:

```sh
quantlinks-transport --help
quantlinks-relay --smoke
quantlinks-gateway --smoke
quantlinks-bootstrap --smoke
quantlinks-propagation --smoke
quantlinks-identity --smoke
quantlinks-update-server --smoke
quantlinks-telemetry-collector --smoke
quantlinks-telemetry-ingest --smoke
```

Role service units live under `packaging/systemd/` and are installed by Linux
packages. See [roles.md](roles.md) for the surface/asset matrix and
[cli-reference.md](cli-reference.md) for flags.

## Configuration and policy

Layers resolve in order: compiled defaults, system policy, user config, session
overrides. Apply changes only through plan/apply after reviewing the typed diff,
provenance, airtime impact, and torn-down sessions/tunnels:

```sh
netctl --state-dir "$STATE" --role headless-relay config explain --json
netctl --state-dir "$STATE" --role headless-relay config plan \
  --expected-generation 0 --patch desired.toml --json
netctl --state-dir "$STATE" --role headless-relay config apply \
  --expected-generation 0 --patch desired.toml --confirm
```

Policy bundles are signed, restrict-only, and named by constraint class (never
by country). Supply repeatable `--policy-bundle PATH` to `netd` or role
binaries; files are bounded/verified and fail closed. Field/E0 operation
requires a signed spectrum policy with non-zero allowed duty cycle. See
[configuration-guide.md](configuration-guide.md),
[settings-reference.md](settings-reference.md), and [policy.md](policy.md).

## Connect third-party applications

Third-party access is off until you install an owner key. `netd` starts
serving access as soon as the key appears, so no restart is needed. Commands
are listed in the [CLI reference](cli-reference.md#quantlinks-access) and
behavior in the [access protocol](access-protocol.md).

### Use the desktop app

In **Settings**, find **Owner approval and services**.

1. Choose a passphrase and select **Turn on app access**.
2. In the other application, start local pairing and pick the node folder
   shown in the panel. Then select **Refresh status**.
3. Enter the grant rules, or paste the `--grant` options the application
   shows. Review every rule. Confirm that both sides show the same pairing
   code and approve.

The same panel lists and revokes grants, creates remote invitations, and
controls what applications may request. Invitations and service records are
saved as files in your Downloads folder. **Approval requests** shows requests
that need your signature, and the identity panel below it enrolls devices.

### Use the CLI on your own computer

Store the passphrase in a file only you can read. The examples abbreviate the
command.

```sh
STATE="$HOME/.local/share/quantlinks"
qa() { quantlinks-access --state-dir "$STATE" "$@"; }
qs() { qa "$@" --passphrase-file "$HOME/quantlinks.pass"; }

qs init
qa pending             # shows id, label, and the pairing code in sas
qs approve PENDING_ID --grant object-list:mailbox:inbox \
  --grant object-transfer:mailbox:inbox --grant object-send:mailbox \
  --grant directory-resolve:mailbox --days 30
```

The desktop app keeps its node in `~/.local/share/quantlinks` on Linux,
`~/Library/Application Support/quantlinks` on macOS, and
`%LOCALAPPDATA%\quantlinks` on Windows. Local pairing works only for an
application running as the same user as `netd`. On macOS the command is inside the app bundle at
`Contents/MacOS/quantlinks-access`.

### Pair over the network

```sh
qs remote-enable 0.0.0.0:7443
qs invite quic://node.example:7443 --out invitation.json
```

Allow that UDP port through the firewall. The invitation must name the
address clients dial. It works once and expires within an hour. Unused
invitations are forgotten when `netd` restarts. After the application uses the
invitation you have five minutes to approve the pairing. The listener setting
survives restarts, and `remote-disable` turns it off.

### Run a headless or system node

A system service runs under its own account, so applications pair with it
over the network. Keep the owner key on your own device. Run the commands on
the node as the service account, for example with `sudo -u quantlinks` and
`/var/lib/quantlinks` on Linux.

```sh
# On your device
quantlinks-access offline-init owner.pub --owner-dir ~/ql-owner --passphrase-file pass
# On the node
quantlinks-access trust-owner owner.pub --state-dir /var/lib/quantlinks

# Repeat these three steps for each signed command
quantlinks-access admin-export export --state-dir /var/lib/quantlinks      # node
quantlinks-access offline-sign --owner-dir ~/ql-owner --export export \
  --bundle bundle -- remote-enable 0.0.0.0:7443 --passphrase-file pass    # device
quantlinks-access admin-submit bundle --state-dir /var/lib/quantlinks      # node
```

`offline-sign` also prints read-only listings such as `pending` and `grants`
from the export. Pass `--out` when signing `invite` offline. To publish a
directory, create the identity with `--mailbox NAME --host ENDPOINT` and sign
`publish-directory NAME FILE` offline. `enroll-service` has to run on the node.

### Receive end-to-end encrypted files

```sh
ME="--home $HOME/ql-identity --passphrase-file $HOME/identity.pass"
quantlinks-access --state-dir "$STATE" identity-init desktop --mailbox inbox $ME
quantlinks-access device-enroll request.json --fingerprint SHOWN_ON_DEVICE $ME
qa identity-publish --home "$HOME/ql-identity" \
  --owner-passphrase-file "$HOME/quantlinks.pass"
```

`quantlinks-access identity-show --home "$HOME/ql-identity"` prints the
identity that other people send to. Directories last 30 days by default. Renew
one with `identity-publish --days 30` and your identity passphrase. Grant a
receiving application `object-list`, `object-transfer`, and
`directory-resolve` on the mailbox, plus `directory-resolve` on the identity.

`enroll-service NAME --out service.json` creates a mailbox whose content the
node itself can read. Use a different name from any personal mailbox.

### Deliver between nodes

`qa delivery` prints this node's `endpoint`. On each node, name the other in
`config.toml` and restart `netd`:

```toml
[messaging]
udp_bind = "0.0.0.0:9478"
udp_peers = ["192.0.2.20:9478"]
udp_peer_ids = ["0123456789abcdef0123456789abcdef"]
```

Senders on other nodes look people up by identity. The node accepts files for
hosted identities and enrolled services, and `ingress-set` opens others.

### Let applications ask and connect

```sh
echo '{"grant_requests": true}' > presence.json
qs presence-set presence.json
echo '{"endpoints": [{"service_id": "chat", "host": "CLIENT_ID",
  "kind": "messages", "shared": true}], "peers": ["PEER_ENDPOINT"]}' > relay.json
qs relay-set relay.json
```

Requesting new access also needs the rule `access-request:node:node`. Answer
with `pending-operations`, then `approve-operation` or `deny-operation`. Both
commands replace the whole policy they set.

### Remove access

```sh
qa grants
qs revoke GRANT_ID
qs revoke-client CLIENT_ID
```

An approved request for new access adds a grant and leaves the earlier one
valid until you revoke it.

## Update server and client workflow

`net-release` produces CycloneDX SBOMs, unsigned manifests, canonical signing
bytes, and verifies signed manifests with ML-DSA-87 + LMS/XMSS. Private signing
keys stay offline/HSM; CI never receives them.

```sh
net-release sbom --output dist/sbom.cdx.json
net-release manifest --artifact dist/linux/quantlinks-linux-x86_64.tar.gz \
  --sbom dist/sbom.cdx.json --release-id v0.1.0 --counter 1 \
  --channel stable --output dist/manifest.json
net-release signing-bytes --manifest dist/manifest.json \
  --output dist/manifest.signing-bytes
# sign offline/HSM, then assemble:
net-release assemble-signed --manifest dist/manifest.json \
  --ml-dsa-signature dist/ml-dsa.sig --stateful-scheme xmss_sha256_h10 \
  --stateful-signature dist/xmss.sig --trust-root dist/trust-root.json \
  --output dist/signed-manifest.json
net-release verify --signed dist/signed-manifest.json \
  --trust-root dist/trust-root.json \
  --artifact dist/linux/quantlinks-linux-x86_64.tar.gz \
  --sbom dist/sbom.cdx.json --channel stable
```

`quantlinks-update-server` serves a local directory of signed manifests and
artifacts over bounded HTTP/static files (`--root`, `--listen`, `--once`,
`--smoke`). Place it behind an operator TLS reverse proxy for HTTPS; it stores
no signing keys and exposes `/healthz` and `/metrics`.

### Daemon update control plane

Configure the daemon with a pinned trust root generated by
`net-release trust-root`, the policy-allowed channel, and optionally an
allowlisted HTTP update-source base URL:

```sh
netd --headless --role headless-relay --state-dir /var/lib/quantlinks \
  --update-trust-root dist/trust-root.json --update-channel stable \
  --update-source http://127.0.0.1:8080
```

Review the verified plan, then apply with `--confirm`:

```sh
netctl --state-dir /var/lib/quantlinks --role headless-relay \
  update plan --manifest dist/signed-manifest.json --json
netctl --state-dir /var/lib/quantlinks --role headless-relay \
  update plan --manifest-url http://127.0.0.1:8080/signed-manifest.json --json
netctl --state-dir /var/lib/quantlinks --role headless-relay --confirm \
  update apply --manifest dist/signed-manifest.json \
  --artifact dist/linux/quantlinks-linux-x86_64.tar.gz --idempotency-key rollout-1
```

Remote URLs are fetched only within the configured `--update-source` allowlist;
traversal/query/fragment tricks and oversized payloads fail closed.

`update plan` verifies signatures, allowed channel, monotonic anti-rollback
counter, delta base (if any), and current active slot; it prints stored/proposed
counter, action, active release, and diff without mutating slots or counters.
`update apply` requires `--confirm`, writes the inactive slot, activates only
after health checks pass (rolling back on failure), and advances the counter
only after healthy activation. The local API rejects read-only sessions and
replay/rollback, tampered, wrong-channel, or digest-mismatched updates.

State lives under `<state-dir>/update/`: `slots/slot-a`, `slots/slot-b`,
`counter.json`, and user-private `state-key.bin`. Artifact input is bounded
(regular local file up to 64 MiB, or small inline payload); release signing keys
remain offline/HSM.

## Telemetry and support bundles

Telemetry is disabled by default. To collect opt-in OTLP/HTTP JSON, configure
`netd --otlp-endpoint URL` and run a compatible collector, for example:

```sh
quantlinks-telemetry-collector --listen 127.0.0.1:4318 --smoke
sudo touch /etc/quantlinks/telemetry-enabled   # systemd unit stays off without sentinel
```

The collector defensively redacts payloads, enforces body bounds, exposes
`/healthz`/`/metrics`, and never enables telemetry itself.

Public telemetry publication is a separate opt-in path. Grant or revoke
consent with `netctl telemetry grant|revoke`, inspect daemon ingest with
`netctl telemetry ingest-status`, and run the authenticated ingest service
with `quantlinks-telemetry-ingest` or `[telemetry] ingest_enabled`. Bind
ingest to loopback or a private network and terminate TLS at a reviewed
reverse proxy. Enrollment, credential revocation, and publication shutdown
are in [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md).
Private support-bundle sharing is in
[runbooks/support-sharing.md](runbooks/support-sharing.md). Inspect
diagnostics and prepare/write reviewed support bundles:

```sh
netctl --state-dir /var/lib/quantlinks --role headless-relay diagnostics --json
netctl --state-dir /var/lib/quantlinks --role headless-relay support-bundle prepare --json
netctl --state-dir /var/lib/quantlinks --role headless-relay --confirm \
  support-bundle write --reviewer alice --expected-digest DIGEST_HEX --json
```

Support bundles are redacted and must be reviewed before export; never include
raw keys/tokens/plaintext. See
[observability-guide.md](observability-guide.md).

## Operations, recovery, and incident response

- **Relay operation:** [runbooks/relay-operation.md](runbooks/relay-operation.md)
- **Identity rotation:** [runbooks/identity-rotation.md](runbooks/identity-rotation.md)
- **Orphaned-route recovery:** [runbooks/orphaned-route-recovery.md](runbooks/orphaned-route-recovery.md)
- **Incident response:** [runbooks/incident-response.md](runbooks/incident-response.md)
- **Telemetry collector:** [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md)
- **Private support sharing:** [runbooks/support-sharing.md](runbooks/support-sharing.md)

`netd` journals intended host-network state before applying it and reconciles
on startup. Inspect with `netd --doctor`/`netctl doctor --json`; repair only
after review with `netd --doctor --repair`/`netctl doctor --repair --confirm`.

**Emergency stop** (`netctl --confirm emergency-stop --reason TEXT` or UI
Network) is idempotent and runs in deterministic order: abort transfers, tear
down tunnels, unannounce, restore host routing, resolver, firewall, and clear
the transmit queue. An empty transmit queue is treated as clear so production
emergency stop completes all steps. Identity keys and airtime/regulatory
ledgers are preserved.

Diagnostics/restart soaks cover journal recovery, stale lock/socket cleanup,
support-bundle redaction, and emergency stop. Host network configuration can
still be modified by other privileged software outside the daemon; residual
risks are in [threat-model.md](threat-model.md).

## Release and supply-chain operations

Release maintainers cut releases from **Actions → Cut release** or with
`scripts/release/cut-release.py`; artifacts land in a draft GitHub release for
review before manual publication. See [release-process.md](release-process.md).

- Build artifacts reproducibly; the frontend bundle must exist first for
  embedded desktop builds:
  `cd crates/net-ui/web && pnpm install --frozen-lockfile && pnpm run build`, then
  `REPRO_PACKAGES=quantlinks-net-release ./scripts/release/verify-reproducible.sh`.
  Desktop reproducibility builds the Tauri shell too, which on Linux requires
  `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`, and `patchelf`; the Continuous Verification reproducible job
  installs these before building.
- Run full local gates: `./scripts/lint.sh all`,
  `./scripts/verify/property-tests.sh`, `./scripts/verify/fuzz-smoke.sh`, and
  `./scripts/verify/commons-acceptance.sh`.
- Scheduled verification covers long fuzzing with retained corpus artifacts,
  sanitizers/Miri/TSan, privileged Linux netns/TUN/resolver lanes, hardware
  measurement metadata, and supply-chain advisory/license/ban diffs.
- Pinned upstream upgrades follow the checklist in
  [release-engineering.md](release-engineering.md);
  `docs/supply-chain-pins.json` records noq, wasmtime, libcrux, Typst, and Kani
  pins.

Security reporting and supported versions follow the
[security policy](../SECURITY.md); residual risks and non-claims are in
[threat-model.md](threat-model.md).
