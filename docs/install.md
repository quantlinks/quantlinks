# Install and upgrade

quantlinks ships reproducible source code and platform artifacts for Linux,
macOS, and Windows. Check the release evidence (`SBOM`, provenance, and
signature verification instructions in `release-engineering.md` and
`update-signing.md`) before deploying an artifact to an untrusted machine.
Verify release signatures and review [threat-model.md](threat-model.md),
[limits.md](limits.md), and the [security policy](../SECURITY.md).

## Supported platforms

| Platform | Release artifacts | Service / desktop integration |
| --- | --- | --- |
| Linux x86_64 | `.deb`, `.rpm` (when `rpmbuild` is available), `.tar.gz` | systemd units + `quantlinks.desktop` + `p2p://` MIME handler |
| macOS 13+ (`x86_64` + `arm64`) | `Quantlinks.app`, `.dmg`, notary-ready `.zip` | LaunchDaemon plist + `SMAppService` registrar helper |
| Windows x86_64/arm64 MSVC | NSIS installer (`.exe`) + zip payload | SCM `quantlinks-netd` service, Wintun DLL, shortcuts, `p2p://` protocol |

## Using the installed app

The desktop app runs as your user and starts a personal desktop node
automatically on launch. It keeps node state in your per-user data directory:

| Platform | Default desktop state directory |
| --- | --- |
| Linux | `$XDG_DATA_HOME/quantlinks` (defaults to `~/.local/share/quantlinks`) |
| macOS | `~/Library/Application Support/quantlinks` |
| Windows | `%LOCALAPPDATA%\quantlinks` |

On first launch, complete the guided wizard in **Setup**: it selects the node
key handles, 10 Gbps fiber/NAT/discovery defaults, storage path, and VPN mode,
reviews the plan, and offers a QR pairing link. No manual config file edit is
required. The shell reuses a running node in that state directory and starts a
bundled `netd` only when none is reachable.

To point the app at a different node, start `netd` with explicit flags and
launch the shell with the same values:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks-custom"
quantlinks-desktop --state-dir "$HOME/.local/share/quantlinks-custom" --role desktop
```

Passing `--state-dir`, `--role`, or `--session-file` disables automatic node
startup; the shell connects only to the node you started. For remote or admin
web access, add `--web --web-port 9443` to a user-run `netd` and open the
authenticated loopback URL described in [Using the app](app-guide.md). See
[quickstart.md](quickstart.md) for the shortest first-run path and
[operator-guide.md](operator-guide.md) for service-account operation.

The packaged service units run `headless-relay` under a service account
(`/var/lib/quantlinks` on Linux, `/Library/Application Support/quantlinks/state`
on macOS, and `%PROGRAMFILES%\quantlinks\state` on Windows). They are separate
from the desktop app's personal node and are optional for always-on servers and
relays.

## Linux packages

```sh
sudo dpkg -i quantlinks_*.deb
# or
sudo rpm -i quantlinks-*.rpm
# or unpack the portable tarball
tar -xzf quantlinks-linux-x86_64-unknown-linux-gnu.tar.gz -C /opt/quantlinks
```

The package installs binaries under `/usr/bin`, systemd units under
`/lib/systemd/system`, desktop/MIME assets under `/usr/share`, docs/licenses
under `/usr/share/quantlinks`, and a hardened `quantlinks-netd.service` for
`headless-relay` with `CAP_NET_ADMIN` only. The desktop app does not require
this service; it starts its own user-scoped personal node.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now quantlinks-netd
systemctl status quantlinks-netd
sudo -u quantlinks netctl --state-dir /var/lib/quantlinks --role headless-relay status --json
```

Role units (`quantlinks-transport`, `-relay`, `-gateway`, `-bootstrap`,
`-propagation`, `-update-server`, `-telemetry-collector`) are installed for
operators who want to run them individually. The telemetry collector unit only
starts when `/etc/quantlinks/telemetry-enabled` exists.

Upgrades replace binary/package files and preserve state under
`/var/lib/quantlinks` and the update counter outside the install slots. To
remove:

```sh
sudo dpkg -r quantlinks   # or: sudo rpm -e quantlinks
```

## macOS app bundle

The universal app is built with `packaging/macos/build-universal.sh` and staged
as `Quantlinks.app` with a `.dmg` and `.zip`. Open the `.dmg`, copy the app to
`/Applications`, and launch it. The app includes the shared frontend bundle,
the desktop shell, role binaries, daemon components, licenses, and docs.

For local/CI smoke builds, the app is ad-hoc signed. For distribution signing
and notarization, provide operator credentials through
`scripts/release/notarize-macos.sh`; credentials are never read from the repo.
macOS 13.0 is the minimum supported release. The daemon LaunchDaemon is
registered through the bundled `SMAppService` helper
(`Contents/Helpers/register-daemon.sh`) at install/run time.

## Windows NSIS installer

Run the installer from an elevated prompt. It:

- copies `netd.exe`, `netctl.exe`, `quantlinks-access.exe`, the desktop app, role binaries, and
  architecture-matched `wintun.dll` to `Program Files\quantlinks`;
- registers `p2p://` links and Start Menu/Desktop shortcuts;
- creates the `quantlinks-netd` SCM service with crash recovery and Wintun
  provisioning at install time.

Silent install/uninstall smoke commands in CI use `/S`. The installer checks
PE machine type for `netd.exe` and `wintun.dll` before installing.

## Platform capabilities and restrictions

- **Linux:** TUN via `/dev/net/tun` requires `CAP_NET_ADMIN` or root; full
  systemd role units, `.deb`/`.rpm`/tarball packaging, optional compio/io_uring
  transport feature, and optional split-tunneling policy-routing feature.
- **macOS 13+:** universal app (`x86_64` + `arm64`), utun 4-byte header,
  LaunchDaemon via `SMAppService`; split tunneling requires Network Extension
  entitlement/notarization and is reported unavailable otherwise.
- **Windows x86_64/arm64 MSVC:** NSIS installer with SCM service and
  architecture-matched `wintun.dll`; URO/USO offload options are disabled;
  split tunneling requires a signed WFP callout driver and is reported
  unavailable otherwise.
- Optional build features: `quantlinks-net-air-iface/hardware` (live serial radio) and
  `quantlinks-node-daemon/hardware` (release packages enable live USB-serial RNode/KISS
  radio attachment); see the [LoRa radio hardware guide](radio-hardware.md),
  `quantlinks-net-transport-io/compio` (Linux io_uring), `quantlinks-net-vpn/split-tunnel`,
  `quantlinks-net-vpn/wintun-embed`, and secondary crypto provider features
  (`quantlinks-net-crypto/providers-libcrux`, `providers-rustcrypto`). Default builds stay
  strict CNSA 2.0 Suite v1.

## Build from source

Prerequisites:

- Rust toolchain pinned by `rust-toolchain.toml` (`rustup show` installs it).
- Node.js 24 + pnpm for the shared frontend/Tauri desktop bundle.
- Python 3 and bash for the packaging scripts and local helper scripts
  (macOS/Linux; Windows contributors can use WSL or Git Bash for the scripts).
- Linux build deps: `libasound2-dev`, `libv4l-dev`, and `pkg-config` for the
  bundled media process. Linux Tauri deps: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`; optional
  `rpm`, `dpkg-dev`, `pnpm`. These dependencies are also required by
  `verify-reproducible.sh` when it builds the embedded desktop shell.
- Windows: MSVC build tools, NASM (`aws-lc-sys`), NSIS for the installer, and a
  provisioned `wintun.dll` for release packaging.

Install the pinned development tools in one command:

```sh
./scripts/install-dev-tools.sh           # macOS / Linux / WSL / Git Bash
pwsh ./scripts/install-dev-tools.ps1    # native Windows PowerShell
```

The default install covers the core tools plus the contributor hooks and local
lint suite; use `--core` for only `dev.sh`/workspace build tools, `--desktop`
for Tauri desktop prerequisites, `--verification` for optional verification
lanes (Kani 0.68.0, nightly Rust with Miri, `cargo-llvm-cov`,
`cargo-nextest`, Playwright browsers), and `--all` for everything. Versions
are pinned in `scripts/dev-tools.env`.

Check the core tools with:

```sh
./scripts/check-dev-tools.sh --core
```

For contributor hooks and the complete local lint suite, the installer adds
`gitleaks`, `ast-grep`, `semgrep`, `cargo-deny`, `typos`, `shellcheck`, and
Typst 0.15.1; see [CONTRIBUTING.md](https://github.com/quantlinks/quantlinks/blob/main/CONTRIBUTING.md#prepare-your-environment)
and `./scripts/check-dev-tools.sh --all`.

Build and test:

```sh
cargo build --workspace
cargo test --workspace --all-targets --all-features
cd crates/net-ui/web && pnpm install --frozen-lockfile && pnpm run build && pnpm run typecheck && cd ../../..
./scripts/lint.sh all
```

Build platform artifacts:

```sh
./packaging/linux/build-release.sh       # Linux tarball + .deb/.rpm when tools exist
./packaging/macos/build-universal.sh     # macOS universal app + .dmg/.zip
pwsh ./packaging/windows/build-release.ps1 -WintunDllPath C:\path\to\wintun.dll -RequireInstaller
```

Reproducibility check:

```sh
REPRO_PACKAGES="quantlinks-netctl quantlinks-net-release quantlinks-node-daemon quantlinks-net-obs" ./scripts/release/verify-reproducible.sh
```

The script requires `crates/net-ui/web/dist/index.html` because the desktop
binary embeds the frontend bundle. Build the frontend first.

Production artifacts are built with the platform packaging scripts above;
those same scripts embed the frontend, signed service assets, role binaries,
and documentation site, and are the supported way to produce installable
packages from source. Contributor-only incremental builds and isolated local
state use `scripts/dev.sh`; see
[CONTRIBUTING.md](https://github.com/quantlinks/quantlinks/blob/main/CONTRIBUTING.md#prepare-your-environment). The development
helper is intentionally not part of the installed production workflow.

## Verify release artifacts

`net-release` emits CycloneDX SBOMs, manifest templates, and verification
helpers. Offline/HSM signing and `net-release verify` usage are documented in
`docs/update-signing.md` and `docs/release-engineering.md`:

```sh
net-release verify --signed dist/signed-manifest.json   --trust-root dist/trust-root.json --artifact dist/linux/quantlinks-linux-x86_64.tar.gz   --sbom dist/sbom.cdx.json --channel stable
```

Never accept private keys or tokens in CI, shell history, issue attachments, or
support bundles. Telemetry is opt-in and disabled by default.
