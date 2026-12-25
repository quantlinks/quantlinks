# Quick start

This guide gets you from a clean machine to a running quantlinks node using a
prebuilt release artifact or a production package built from source. quantlinks is a prototype: do not
use it for production secrets or as a security-audited service. See the
[security policy](../SECURITY.md) and [threat model](threat-model.md).

## Choose a path

| I want to... | Start here |
| --- | --- |
| Try the desktop/web control plane from an installed package | Install the release artifact below, then follow [Using the app](app-guide.md) |
| Build production packages from source | Follow [Build a production artifact from source](#build-a-production-artifact-from-source) below |
| Manage a node from a terminal | Install the package and use `netctl` after `netd` starts |
| Run a headless relay or field node | Follow the [headless section](#4-try-a-headless-or-constrained-node) below |
| Walk through two local nodes exchanging a message | Read the [two-node tutorial](two-node-tutorial.md) |
| Build from source | See [install.md](install.md) for prerequisites and reproducible builds |
| Understand every feature/program | See [features.md](features.md), [programs.md](programs.md), and [settings-reference.md](settings-reference.md) |

## Try the desktop app first

If a release package is available for your platform, this is the shortest path
to a working node. You do not need a terminal.

1. Install the package using the [install guide](install.md), then open
   **Quantlinks**.
2. The guided setup wizard opens on first launch. Enter a display name, keep
   or adjust the fast-transfer defaults, choose whether to enable the VPN, and
   review the configuration plan.
3. Confirm **Apply configuration**. **Overview** then shows connection state,
   peer count, latency, throughput, encryption health, and VPN controls.
4. Open **Peers & Requests**, copy your pairing link or QR code, and send it to
   the person you want to connect with.
5. Open **Connect**, enter their contact address, and send a message. Drag a
   file onto the drop zone to share it.

![Guided setup wizard](assets/screenshots/setup.png "Guided setup")

Continue with [Using the app](app-guide.md) for every workflow, or use the
command-line path below to run a node without the desktop shell.

## Build a production artifact from source

If a prebuilt artifact is not available for your platform, build the production
package with the platform packaging script (these are the supported release
entry points; they embed the frontend, daemon, CLI, desktop shell, role
binaries, service units, and documentation site):

```sh
git clone https://github.com/quantlinks/quantlinks.git
cd quantlinks

# Linux: tarball, .deb, and .rpm (when packaging tools are installed)
./packaging/linux/build-release.sh

# macOS: Quantlinks.app, .dmg, and .zip
./packaging/macos/build-universal.sh

# Windows (PowerShell): NSIS installer and zip payload
pwsh ./packaging/windows/build-release.ps1 -WintunDllPath C:\path\to\wintun.dll -RequireInstaller
```

Install the resulting package with the platform commands in
[install.md](install.md#using-the-installed-app) or the section below. Build
prerequisites are Rust via `rustup`, Node.js 24 + pnpm, Python 3, bash, and the
Tauri platform libraries listed in
[install.md](install.md#build-from-source). Contributor-only incremental builds
and the isolated `scripts/dev.sh` workflow are documented in
[CONTRIBUTING.md](https://github.com/quantlinks/quantlinks/blob/main/CONTRIBUTING.md#prepare-your-environment) and are not
needed to install or run quantlinks.

## Where the commands live

The examples below use command names such as `netd`, `netctl`, and
`quantlinks-desktop`. Their locations depend on how you obtained quantlinks:

| Source | Commands and binaries |
| --- | --- |
| Staged production build | `dist/linux/bin/` or the `bin/` directory in the release archive (`dist/linux/bin/netd`, `dist/linux/bin/netctl`, `dist/linux/bin/quantlinks-desktop`) |
| Linux package (`.deb` / `.rpm` / tarball) | `/usr/bin/netd`, `/usr/bin/netctl`, `/usr/bin/quantlinks-desktop`, and role binaries on `PATH` |
| macOS app | Inside `/Applications/Quantlinks.app/Contents/MacOS/` (for example `netd`, `netctl`, and `quantlinks-desktop`); add that directory to `PATH` or use full paths |
| Windows installer | `%PROGRAMFILES%\quantlinks\netd.exe`, `netctl.exe`, `quantlinks-desktop.exe`, and role binaries; use full paths or add the directory to `PATH` for the current shell |

For example, from an unpacked release tarball:

```sh
./quantlinks/bin/netd --help
./quantlinks/bin/netctl help
```

On Windows PowerShell, a session-only `PATH` update for the installer looks
like:

```powershell
$env:PATH = "$env:PATH;$env:ProgramFiles\quantlinks"
```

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
See [Where the commands live](#where-the-commands-live) above if a command is
not found in your shell.

## 2. Start a local node

Use a dedicated state directory for first-run experiments so normal user state
is untouched. Replace `netd` below with the path from
[Where the commands live](#where-the-commands-live) if it is not on `PATH`:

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

Check health from another terminal (using the corresponding `netctl` path if
needed):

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

  On macOS and Windows, launch `Quantlinks.app` from Applications or the
  quantlinks Start Menu shortcut; the `quantlinks-desktop` command is inside
  the app bundle/install directory unless you added it to `PATH`. The shell
  tray/menu-bar icon shows connection state, system notifications report
  degraded/blocked transitions, and `p2p://` links open in the app.

- **Loopback web admin:** when started with `--web --web-port 9443`, open
  `http://127.0.0.1:9443/#token=<bearer_token>` where the token is the
  `bearer_token` value from the user-private `<state-dir>/netd-session.json`.
  The token is consumed from the URL fragment into memory and stripped from the
  address bar; never share the URL or session file. To print the URL from the
  session file with a copy-paste command, see
  [Printing the web-admin URL](#printing-the-web-admin-url) below.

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
- **Guided demo:** follow the [two-node tutorial](two-node-tutorial.md) or run
  `./scripts/demo/two-node-message.sh` with installed or staged release binaries
  to watch two local nodes exchange a message.
- **Telemetry:** disabled by default. No account, vendor endpoint, or outbound
  telemetry is required; opt-in OTLP export is explicit (`--otlp-endpoint`),
  and private export or public publication requires an owner-scoped step-up
  telemetry consent grant.

### Printing the web-admin URL

The session file is private to your user; its bearer token is a per-launch
secret. To print the authenticated URL without copying the token by hand, run
the snippet for your shell (replace `$STATE` with your state directory and
adjust the port if needed).

POSIX shell (macOS/Linux/WSL/Git Bash):

```sh
python3 - "$STATE/netd-session.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    token = json.load(handle)["bearer_token"]
print(f"http://127.0.0.1:9443/#token={token}")
PY
```

PowerShell:

```powershell
$token = (Get-Content "$STATE\netd-session.json" -Raw | ConvertFrom-Json).bearer_token
"http://127.0.0.1:9443/#token=$token"
```

The printed URL contains the per-launch bearer token. Use it only in a local
browser on the same machine; do not paste it into issues, chat, or logs.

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

Check that the installed commands start and inspect host state:

```sh
netd --help
netctl help
netd --doctor
```

The conformance vectors and `quantlinks-verify` are part of the source
checkout's verification tooling (they are not installed with release packages).
From a source checkout, run:

```sh
cargo run --locked -p quantlinks-net-verification --bin quantlinks-verify -- \
  conformance --vectors docs/vectors
```

The conformance checker validates the published CC BY 4.0 role/service vectors
without needing a network account. `netd --doctor` inspects durable
host-network journal state without mutating the host; add `--repair` only after
reviewing the report. Stale lock/socket files from crashes or termination are
recovered automatically on restart; a live daemon still blocks duplicates.

## Next steps

- [two-node-tutorial.md](two-node-tutorial.md) — run two local nodes and exchange a first message
- [app-guide.md](app-guide.md) — step-by-step walkthrough of every app workflow and control
- [features.md](features.md) — what you can do and where to find it
- [programs.md](programs.md) — all binaries, defaults, and scripts
- [user-guide.md](user-guide.md) — UI, CLI, and day-to-day usage
- [operator-guide.md](operator-guide.md) — services, updates, recovery
- [settings-reference.md](settings-reference.md) — every setting and restriction
- [troubleshooting.md](troubleshooting.md) — diagnostics and common failures
- [security policy](../SECURITY.md) and [threat model](threat-model.md) — security
  reporting, residual risks, and limitations
