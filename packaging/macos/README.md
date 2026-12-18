# macOS packaging notes

- `build-universal.sh` builds `x86_64-apple-darwin` and `aarch64-apple-darwin`
  and combines `netd`, `netctl`, and `net-release` into universal binaries with
  `lipo`. Default `rustls` + `aws-lc-rs` is used; `fast-apple-datapath` is not
  enabled (stable `sendmsg`/`recvmsg` only).
- TUN devices use `utunN` via `com.apple.net.utun_control`; the daemon runs as
  a root LaunchDaemon registered through `SMAppService` from the signed app
  bundle. See `../launchd/org.quantlinks.netd.plist`.
- Set `MACOS_SIGN_IDENTITY` to a Developer ID identity in the keychain for
  hardened-runtime signing; `scripts/release/notarize-macos.sh` submits and
  staples using `APPLE_ID`, `APPLE_TEAM_ID`, and `APPLE_APP_PASSWORD` from the
  environment. No signing secrets are stored in the repository.
