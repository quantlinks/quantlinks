# Quick start

This guide gets you from a clean machine to a running quantlinks node using
prebuilt release artifacts or a source checkout. quantlinks is a prototype: do
not use it for production secrets or as a security-audited service. See the
[security policy](../SECURITY.md) and [threat model](threat-model.md).

## Choose a path

| I want to... | Start here |
| --- | --- |
| Try the desktop/web control plane | Read [Using the app](app-guide.md), then install the release package or build and use `scripts/dev.sh` |
| Manage a node from a terminal | Install the package and use `netctl` after `netd` starts |
| Run a headless relay or field node | Follow the headless section below |
| Build from source | See [install.md](install.md) for prerequisites and reproducible builds |
| Understand every feature/program | See [features.md](features.md), [programs.md](programs.md), and [settings-reference.md](settings-reference.md) |

## 1. Install an artifact

Download the artifact for your platform from the release page. Packages include
`netd`, `netctl`, `net-release`, role entrypoints, the desktop shell, service
assets, and the localized documentation site.

- **Linux:** install the `.deb` (`sudo dpkg -i quantlinks_*.deb`) or `.rpm`, or
  unpack the tarball.
- **macOS:** open the `.dmg` and install or run `Quantlinks.app` from the
  mounted image. Local smoke builds are ad-hoc signed; notarized builds require
  operator signing credentials. macOS 13+ is required.
- **Windows:** run the NSIS installer
  (`quantlinks-windows-x86_64-pc-windows-msvc-installer.exe`). It installs the
  desktop app, SCM service, `p2p://` handler, `netctl`, role binaries, and the
  architecture-matched `wintun.dll`.

See [install.md](install.md) for detailed per-platform steps and source builds.

## 2. Start a local node

Use a dedicated state directory for first-run experiments so normal user state
is untouched:

```sh
STATE="$HOME/.local/share/quantlinks-quickstart"
netd --role desktop --state-dir "$STATE" --web --web-port 9443
```

`netd` writes a user-private session credential file under the state directory
(`netd-session.json`). Treat that file as a secret: the CLI and web UI use it to
authenticate to the local management API. Raw tokens are never displayed in the
UI or written to logs, support bundles, or update artifacts. Web admin is
loopback-only and disabled unless `--web` is passed explicitly; the renderer
holds no keys or tokens.

Check health from another terminal:

```sh
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
```

## 3. Open and explore the control plane

- **Desktop app:** start `netd` with the state directory and role the shell
  will use (or pass matching flags to the shell), then launch the desktop app:

  ```sh
  netd --role desktop --state-dir "$STATE"
  quantlinks-desktop --state-dir "$STATE" --role desktop
  ```

  The shell tray/menu-bar icon shows connection state, system notifications
  report degraded/blocked transitions, and `p2p://` links open in the app.
- **Loopback web admin:** when started with `--web --web-port 9443`, open
  `http://127.0.0.1:9443/#token=<bearer_token>` where the token is the
  `bearer_token` value from the user-private `<state-dir>/netd-session.json`.
  The token is consumed from the URL fragment into memory and stripped from the
  address bar; never share the URL or session file. For development,
  `./scripts/dev.sh` prints and opens this authenticated URL automatically.
- **UI surfaces:** Overview, Connect, Peers & Requests, Transfers, Sites,
  Media, Plugins, Network, Policy, Resilience, Diagnostics, Settings, and Docs.
  All configuration mutations are staged as plans and require reviewing the
  typed diff plus explicit confirmation before apply. The step-by-step
  workflow, exact control labels, and safety confirmations are in the
  [Using the app guide](app-guide.md); the pinned in-app reference is the
  [control-plane guide](../crates/net-ui/web/docs/ui-guide.md).
- **CLI:** `netctl --state-dir "$STATE" --role desktop help` lists commands;
  `status`, `doctor`, `config explain`, `policy explain`, `crypto status`,
  `resilience explain`, `diagnostics`, `messages`, and `events` are good first
  checks.
- **Telemetry:** disabled by default. No account, vendor endpoint, or outbound
  telemetry is required; opt-in OTLP export is explicit (`--otlp-endpoint`),
  and private export or public publication requires an owner-scoped step-up
  telemetry consent grant.

## 4. Try a headless or constrained node

```sh
# Headless relay on a workstation
netd --headless --role headless-relay --state-dir "$HOME/.local/share/quantlinks-relay"

# Field E0 node: requires a signed spectrum policy bundle for transmitting
netd --role field-relay --state-dir "$HOME/.local/share/quantlinks-field" \
  --policy-bundle /path/to/signed-spectrum-policy.json
```

`--policy-bundle` is repeatable and accepts verified JSON `SignedPolicyBundle`
files up to 1 MiB; bundles merge restrictively. Missing or invalid spectrum
policy fails closed for field/E0 operation. Role binaries are also installed
individually:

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

## 5. Configure safely

Stage, review, and apply configuration with an expected generation:

```sh
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop config plan \
  --expected-generation 0 --patch desired.toml --json
netctl --state-dir "$STATE" --role desktop config apply \
  --expected-generation 0 --patch desired.toml --confirm
```

`--desired 'TOML'` is also accepted. See
[configuration-guide.md](configuration-guide.md) and
[settings-reference.md](settings-reference.md).

## 6. Verify your install

```sh
netd --help
netctl help
quantlinks-verify conformance --vectors docs/vectors
netd --doctor
```

The conformance checker validates the published CC BY 4.0 role/service vectors
without needing a network account. `netd --doctor` inspects durable
host-network journal state without mutating the host; add `--repair` only after
reviewing the report. Stale lock/socket files from crashes or termination are
recovered automatically on restart; a live daemon still blocks duplicates.

## Next steps

- [app-guide.md](app-guide.md) — step-by-step walkthrough of every app workflow and control
- [features.md](features.md) — implemented features and exposure
- [programs.md](programs.md) — all binaries, defaults, and scripts
- [user-guide.md](user-guide.md) — UI, CLI, and day-to-day usage
- [operator-guide.md](operator-guide.md) — services, updates, recovery
- [settings-reference.md](settings-reference.md) — every setting and restriction
- [troubleshooting.md](troubleshooting.md) — diagnostics and common failures
- [security policy](../SECURITY.md) and [threat model](threat-model.md) — security
  reporting, residual risks, and limitations
