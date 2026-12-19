# Operator guide

This guide is for operators running `netd`, dedicated role entrypoints, update
signing/distribution, and observability services. It links to the runbooks and
release docs for full procedures.

## Services and roles

The privileged daemon is the single owner of identity keys, TUN devices,
sockets, and host routing policy:

```sh
# Linux (systemd unit installed by package)
sudo systemctl enable --now quantlinks-netd
sudo systemctl status quantlinks-netd

# Direct invocation
netd --headless --role headless-relay --state-dir /var/lib/quantlinks

# Field E0 node (requires signed spectrum PolicyBundle)
netd --role field-relay --state-dir /var/lib/quantlinks-field   --policy-bundle /etc/quantlinks/spectrum-policy.json
```

Windows uses the `quantlinks-netd` SCM service installed by
`Install-NetdService.ps1`/NSIS; macOS uses the LaunchDaemon registered through
`SMAppService`. Service privilege is confined to installation and the minimal
capability set (`CAP_NET_ADMIN` on Linux); `netd` does not self-elevate.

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
```

Role service units live under `packaging/systemd/` and are installed by Linux
packages. See `roles.md` for the surface/asset matrix.

## Configuration and policy

Configuration layers resolve in order: compiled defaults, system policy, user
config, session overrides. Apply changes through plan/apply after reviewing the
typed diff, provenance, airtime impact, and torn-down sessions/tunnels:

```sh
netctl config explain --json
netctl config plan --patch desired.toml --json
netctl config apply --patch desired.toml --confirm
```

Policy bundles are signed, restrict-only, and named by constraint class (never
by country). See `policy.md`, `configuration-guide.md`, and
`config-reference.md`.

## Update server and client workflow

`net-release` produces CycloneDX SBOMs, unsigned manifests, canonical signing
bytes, and verifies signed manifests with ML-DSA-87 + LMS/XMSS. Private release
signing keys stay offline/HSM; CI never receives them.

```sh
net-release sbom --output dist/sbom.cdx.json
net-release manifest --artifact dist/linux/quantlinks-linux-x86_64.tar.gz   --sbom dist/sbom.cdx.json --release-id v0.1.0 --counter 1   --channel stable --output dist/manifest.json
net-release signing-bytes --manifest dist/manifest.json --output dist/manifest.signing-bytes
# sign offline/HSM, then:
net-release assemble-signed --manifest dist/manifest.json   --ml-dsa-signature dist/ml-dsa.sig --stateful-scheme xmss_sha256_h10   --stateful-signature dist/xmss.sig --trust-root dist/trust-root.json   --output dist/signed-manifest.json
net-release verify --signed dist/signed-manifest.json --trust-root dist/trust-root.json   --artifact dist/linux/quantlinks-linux-x86_64.tar.gz --sbom dist/sbom.cdx.json --channel stable
```

`quantlinks-update-server` serves a local directory of signed manifests and
artifacts over bounded HTTP/static files (`--root`, `--listen`, `--once`,
`--smoke`). Place it behind an operator TLS reverse proxy for HTTPS publication;
the reference server stores no signing keys. See `update-signing.md`.

## Telemetry and support bundles

Telemetry is disabled by default. To collect opt-in OTLP/HTTP JSON, configure an
endpoint on `netd` (`--otlp-endpoint`) and run a compatible collector, for
example the reference `quantlinks-telemetry-collector`:

```sh
quantlinks-telemetry-collector --listen 127.0.0.1:4318 --smoke
sudo touch /etc/quantlinks/telemetry-enabled   # systemd unit stays off without this sentinel
```

The collector defensively redacts payloads, enforces body bounds, and never
enables telemetry by itself. Support bundles are redacted by default and must
be reviewed before export; never include raw keys/tokens.

## Operations, recovery, and incident response

- **Relay operation:** `runbooks/relay-operation.md`
- **Identity rotation:** `runbooks/identity-rotation.md`
- **Orphaned-route recovery:** `runbooks/orphaned-route-recovery.md`
- **Incident response:** `runbooks/incident-response.md`

`netd` journals intended host-network state before applying it and reconciles on
startup. Inspect with `netd --doctor`/`netctl doctor --json`; repair only after
review with `--repair`/`doctor --repair --confirm`. Emergency stop and crash
soaks are covered in verification.

## Release and supply-chain operations

Release maintainers cut releases from **Actions → Cut release** or with
`scripts/release/cut-release.py`; artifacts land in a draft GitHub release for
review before manual publication. See `docs/release-process.md`.

- Build artifacts reproducibly (frontend bundle must be built first for desktop):
  `REPRO_PACKAGES=net-release ./scripts/release/verify-reproducible.sh`.
- Run full local gates: `./scripts/lint.sh all`, `./scripts/verify/property-tests.sh`,
  `./scripts/verify/fuzz-smoke.sh`, and `./scripts/verify/commons-acceptance.sh`.
- Scheduled verification covers long fuzzing with retained corpus artifacts,
  sanitizers/Miri/TSan, privileged Linux netns/TUN/resolver lanes, hardware
  measurement metadata, and supply-chain advisory/license/ban diffs.
- Pinned upstream upgrades follow the checklist in `release-engineering.md`;
  `docs/supply-chain-pins.json` records noq, wasmtime, libcrux, codecs, Typst,
  and Kani pins.
