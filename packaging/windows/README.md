# Windows packaging notes

`build-release.ps1` builds the Windows MSVC workspace binaries and the Tauri
desktop shell, validates that `wintun.dll` matches `netd.exe` PE machine
architecture, stages the payload under `dist/windows/`, and builds a real NSIS
installer (`quantlinks-windows-<target>-installer.exe`) when `makensis` is
available (required when `REQUIRE_INSTALLER=1`). The installer places `netd`,
`netctl`, `quantlinks-access`, role entrypoints, update server, telemetry collector, desktop app,
and `wintun.dll`, registers `p2p://` links, creates shortcuts, and installs the
`quantlinks-netd` SCM service with crash recovery. Install/uninstall never
requires runtime self-elevation from the daemon.
