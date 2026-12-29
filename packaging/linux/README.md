# Linux packaging notes

`build-release.sh` builds reproducible Linux release binaries and stages
installable packages under `dist/linux/`:

- `quantlinks-linux-<target>.tar.gz` with `bin/` (netd, netctl, quantlinks-access, net-release,
  role entrypoints, update server, telemetry collector, desktop binary),
  systemd units, desktop entry/MIME registration, icons, licenses, and docs.
- `quantlinks_<version>_<arch>.deb` when `dpkg-deb` is available (required when
  `REQUIRE_NATIVE_PACKAGES=1`), installing binaries under `/usr/bin`, systemd
  units under `/lib/systemd/system`, desktop files under `/usr/share`, and
  optional compio build support via `WITH_COMPIO=1`.
- `quantlinks-<version>-1.<arch>.rpm` when `rpmbuild` is available (required
  when `REQUIRE_NATIVE_PACKAGES=1`).
- `SHA384SUMS` and per-file `.sha384` checksums.

Install/uninstall smoke checks are run by `scripts/release/smoke-package.sh`
and the release workflow. Native packages must not embed private signing keys.
