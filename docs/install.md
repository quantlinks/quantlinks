# Install and upgrade

quantlinks ships reproducible source code and platform artifacts for Linux,
macOS, and Windows. Check the release evidence (`SBOM`, provenance, and
signature verification instructions in `release-engineering.md` and
`update-signing.md`) before deploying an artifact to an untrusted machine.

> Prototype notice: builds are not production-hardened or independently
> security-audited. Verify release signatures and review
> [threat-model.md](threat-model.md), [limits.md](limits.md), and the
> [security policy](../SECURITY.md). For an overview of every program and
> feature see [programs.md](programs.md), [features.md](features.md), and
> [settings-reference.md](settings-reference.md).

## Supported platforms

| Platform | Release artifacts | Service / desktop integration |
| --- | --- | --- |
| Linux x86_64 | `.deb`, `.rpm` (when `rpmbuild` is available), `.tar.gz` | systemd units + `quantlinks.desktop` + `p2p://` MIME handler |
| macOS 13+ (`x86_64` + `arm64`) | `Quantlinks.app`, `.dmg`, notary-ready `.zip` | LaunchDaemon plist + `SMAppService` registrar helper |
| Windows x86_64/arm64 MSVC | NSIS installer (`.exe`) + zip payload | SCM `quantlinks-netd` service, Wintun DLL, shortcuts, `p2p://` protocol |

## Using the installed app

The installed services and the desktop shell use explicit state directories and
roles. The packaged service units run `headless-relay` under a service account
(`/var/lib/quantlinks` on Linux); the desktop shell defaults to `--role desktop`
and `--state-dir quantlinks-state`. To use the full desktop control plane with
your own node, run `netd` as your user with a matching state directory and role,
then launch the shell with the same flags:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks"
quantlinks-desktop --state-dir "$HOME/.local/share/quantlinks" --role desktop
```

On first launch, open **Setup** in the control plane and complete the guided
wizard: it selects the node key handles, 10 Gbps fiber/NAT/discovery defaults,
storage path, VPN mode, reviews the plan, and offers a QR pairing link. No
manual config file edit is required. The desktop app can also reach an
installed service if it has access to that service's local socket and
user-private session file; pass the matching `--state-dir`/`--role` or
`--session-file`. For remote or admin web access, add
`--web --web-port 9443` to a user-run `netd` and open the authenticated
loopback URL described in [Using the app](app-guide.md). See
[quickstart.md](quickstart.md) for a minimal first run and
[operator-guide.md](operator-guide.md) for service-account operation.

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
under `/usr/share/quantlinks`, and enables the hardened
`quantlinks-netd.service` for `headless-relay` with `CAP_NET_ADMIN` only.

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

- copies `netd.exe`, `netctl.exe`, the desktop app, role binaries, and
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
  `net-transport-io/compio` (Linux io_uring), `net-vpn/split-tunnel`,
  `quantlinks-net-vpn/wintun-embed`, and secondary crypto provider features
  (`net-crypto/providers-libcrux`, `providers-rustcrypto`). Default builds stay
  strict CNSA 2.0 Suite v1.

## Build from source

Prerequisites:

- Rust toolchain pinned by `rust-toolchain.toml` (`rustup show` installs it).
- Node.js 24 + pnpm for the shared frontend/Tauri desktop bundle.
- Python 3 and bash for the packaging scripts and local helper scripts
  (macOS/Linux; Windows contributors can use WSL or Git Bash for the scripts).
- Linux Tauri deps: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`; optional
  `rpm`, `dpkg-dev`, `pnpm`. These dependencies are also required by
  `verify-reproducible.sh` when it builds the embedded desktop shell.
- Windows: MSVC build tools, NASM (`aws-lc-sys`), NSIS for the installer, and a
  provisioned `wintun.dll` for release packaging.

Check the core tools with:

```sh
./scripts/check-dev-tools.sh --core
```

For contributor hooks and the complete local lint suite, also install
`gitleaks`, `ast-grep`, `semgrep`, `cargo-deny`, `typos`, `shellcheck`, and
Typst 0.15.1; see [CONTRIBUTING.md](https://github.com/quantlinks/quantlinks/blob/main/CONTRIBUTING.md#prepare-your-environment)
and `./scripts/check-dev-tools.sh --all`. Optional extra verification lanes use
Kani 0.68.0 and nightly Rust for fuzz/sanitizers/Miri.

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
REPRO_PACKAGES="netctl net-release node-daemon net-obs" ./scripts/release/verify-reproducible.sh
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
