# Quick start

This guide gets you from a clean machine to a running quantlinks node using
prebuilt release artifacts or a source checkout. quantlinks is a prototype: do
not use it for production secrets or as a security-audited service.

## Choose a path

| I want to... | Start here |
| --- | --- |
| Try the desktop/web control plane | Install the release package for your OS, then run `netd --role desktop --web --web-port 9443` |
| Manage a node from a terminal | Install the package and use `netctl` after `netd` starts |
| Run a headless relay or field node | Follow the headless section below |
| Build from source | See [install.md](install.md) for prerequisites and reproducible builds |

## 1. Install an artifact

Download the artifact for your platform from the release page. Packages include
`netd`, `netctl`, `net-release`, role entrypoints, the desktop shell, service
assets, and the localized documentation site.

- **Linux:** install the `.deb` (`sudo dpkg -i quantlinks_*.deb`) or `.rpm`, or
  unpack the tarball.
- **macOS:** open the `.dmg` and install or run `Quantlinks.app` from the
  mounted image. Local smoke builds are ad-hoc signed; notarized builds require
  operator signing credentials.
- **Windows:** run the NSIS installer
  (`quantlinks-windows-x86_64-pc-windows-msvc-installer.exe`). It installs the
  desktop app, SCM service, `p2p://` handler, `netctl`, role binaries, and the
  architecture-matched `wintun.dll`.

See [install.md](install.md) for detailed per-platform steps and source builds.

## 2. Start a local node

Use a dedicated state directory for first-run experiments so your normal user
state is untouched:

```sh
STATE="$HOME/.local/share/quantlinks-quickstart"
netd --role desktop --state-dir "$STATE" --web --web-port 9443
```

`netd` writes a user-private session credential file under the state directory
(`netd-session.json`). Treat that file as a secret: the CLI and web UI use it to
authenticate to the local management API. Raw tokens are never displayed in the
UI or written to logs, support bundles, or update artifacts.

Check health from another terminal:

```sh
netctl --state-dir "$STATE" --role desktop status --json
```

## 3. Explore the control plane

- **Desktop/web UI:** open the desktop app (or the local loopback web admin when
  started with `--web --web-port 9443`). The UI surfaces Overview, Connect,
  Peers & Requests, Transfers, Sites, Media, Plugins, Network, Policy,
  Resilience, Diagnostics, Settings, and Docs.
- **CLI:** `netctl --state-dir "$STATE" --role desktop help` lists commands;
  `netctl status`, `netctl doctor`, `netctl config explain`, and
  `netctl policy explain` are good first checks.
- **Telemetry:** disabled by default. No account, vendor endpoint, or outbound
  telemetry is required.

## 4. Try a headless or constrained node

```sh
# Headless relay on a workstation
netd --headless --role headless-relay --state-dir "$HOME/.local/share/quantlinks-relay"

# Field E0 node: requires a signed spectrum policy bundle for transmitting
netd --role field-relay --state-dir "$HOME/.local/share/quantlinks-field"   --policy-bundle /path/to/signed-spectrum-policy.json
```

Role binaries are also installed individually:

```sh
quantlinks-transport --smoke
quantlinks-relay --smoke
quantlinks-gateway --smoke
quantlinks-bootstrap --smoke
quantlinks-propagation --smoke
quantlinks-identity --smoke
quantlinks-update-server --smoke
quantlinks-telemetry-collector --smoke
```

## 5. Verify your install

```sh
netd --help
netctl help
quantlinks-verify conformance --vectors docs/vectors
netd --doctor
```

The conformance checker validates the published CC BY 4.0 role/service vectors
(v1 + v2) without needing a network account. `netd --doctor` inspects durable
host-network journal state without mutating the host; add `--repair` only after
reviewing the report.

## Next steps

- [install.md](install.md) — install, upgrade, services, and source builds
- [user-guide.md](user-guide.md) — UI, CLI, and day-to-day usage
- [operator-guide.md](operator-guide.md) — services, roles, updates, recovery
- [cli-reference.md](cli-reference.md) — commands and flags
- [configuration-guide.md](configuration-guide.md) — config, policy, and plans
- [troubleshooting.md](troubleshooting.md) — diagnostics and common failures
- [threat-model.md](threat-model.md) and [verification.md](verification.md) —
  prototype notice, residual risks, and verification gates
