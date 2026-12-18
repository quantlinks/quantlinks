# Service-manager assets

This directory contains install-time service assets for the privileged `netd`
daemon. All privilege is confined to service installation and the explicitly
granted capability set; `netd` never escalates privileges at runtime.

- `systemd/quantlinks-netd.service` — hardened systemd unit with only
  `CAP_NET_ADMIN`, `NoNewPrivileges=true`, `ProtectSystem=strict`, a syscall
  filter, and `Restart=on-failure`.
- `launchd/org.quantlinks.netd.plist` — macOS LaunchDaemon plist intended to be
  registered through `SMAppService` during installation.
- `windows/Install-NetdService.ps1` — Windows SCM installer that copies
  `netd.exe` and provisions the Wintun `wintun.dll` driver at install time,
  then creates the `quantlinks-netd` service with crash recovery.

Run `./scripts/lint.sh assets` (also part of `./scripts/lint.sh`) to validate
the unit directives, plist structure, and Windows installer invariants locally
and in CI.
