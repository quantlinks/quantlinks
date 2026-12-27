# quantlinks-net-ui

Shared, unprivileged control-plane frontend for quantlinks. The same compiled
bundle is embedded in the Tauri v2 desktop shell and served by `netd --web` on
loopback for relay appliances and remote administration.

## Trust boundary

- The renderer holds no identity keys, bearer token, or session chain.
- In the desktop shell, `net_api_call` is the only renderer data IPC command; it
  delegates to the thin `netctl` local client over the user-scoped socket or
  Named Pipe and resolves the user-only session file in the shell.
- In web mode, `netd --web` serves static assets with strict CSP and requires the
  per-launch bearer token, matching `Host` and `Origin`, and no cookies on every
  `/api/*` call. The token is consumed from the URL fragment into memory and is
  never displayed or persisted.
- System webviews (WebView2/Blink, WKWebView, WebKitGTK) differ in rendering and
  accessibility and are not treated as a memory-safety boundary.
- The renderer network surface is limited to same-origin bundled assets and the
  local `/api/*` bridge. The CSP forbids remote code, inline script/style, and
  external connections.

## Surfaces

Overview, Contacts (capability delegation inbox), Messages (per-peer
conversations, unread, composer, and nearby path/radio status), Connect
(intent presets and pause), Transfers, Sites, Media, Plugins, Network (routes/resolver/kill
switch/emergency stop/plan-apply diff), Policy, Resilience, Diagnostics
(qlog/service/metrics dashboard, link budget, leak test, redacted support
bundle, doctor, signed update plan/apply, telemetry consent, telemetry ingest
status, support inbox and authorized bundle reads, fast-path tunnels, mesh
paths, resource transfers, radio modem, probes), Settings (schema-driven forms
with provenance), and Docs (versioned markdown pinned to build anchors with
contextual help deep links).

Delegations are shown as effect previews, provenance chains, and scoped
one-click revocations; raw tokens are never rendered. Encodings, CIDs, and byte
ranges live behind a developer disclosure. Configuration edits, kill-switch
changes, support-bundle writes, update applies, doctor repair, and emergency
stop are gated behind explicit review/confirmation controls.

The desktop shell (Tauri v2) accepts `--state-dir`, `--role`, `--session-file`,
repeatable `--diagnostics-url NAME=URL`, and `--diagnostics-smoke`. It resolves
the local endpoint and session file for the matching state directory/role (or
explicit session file), updates tray connection icons/tooltips and host
diagnostics, sends notifications for degraded/blocked transitions and
emergency-stop completion, and registers `p2p://` links. With no state flags it
uses the per-user data directory (`~/.local/share/quantlinks` on Linux,
`~/Library/Application Support/quantlinks` on macOS, `%LOCALAPPDATA%\quantlinks`
on Windows), reuses a reachable node there, and otherwise launches the sibling
`netd --role desktop` for that directory until the shell exits. Explicit
`--state-dir`/`--role`/`--session-file` flags disable automatic startup; see
`docs/app-guide.md` for the full desktop/web walkthrough.

## Localization and accessibility

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale. Catalogues are Fluent messages with named placeholders, CLDR
plural selectors, and gender selectors. `ar` switches to RTL with bidi isolation,
`zh-CN` uses strict CJK line breaking, and bundled Noto variable fonts ship in
`web/dist/fonts`. Dates, numbers, bytes, RTT, and throughput use `Intl`
formatters. Canonical NFC normalization and locale-aware collation use ICU4X in
the Rust crate. Non-English catalogs are marked as machine-generated pending
human review.

`build.rs` fails the build if a launch-locale message is missing, placeholder
sets differ, the machine-translation marker is absent, the pinned documentation
anchors are incomplete, or the compiled frontend bundle is missing.

## Build, test, and desktop shell

```sh
cd crates/net-ui/web
pnpm install --frozen-lockfile
pnpm run build        # writes web/dist embedded by build.rs
pnpm run lint         # type-aware Oxlint over app, tests, and scripts
pnpm run typecheck    # strict TypeScript compiler check
pnpm exec playwright install chromium webkit
pnpm run test         # surfaces, axe accessibility, CSP/security, screenshots
```

Playwright runs every surface on Chromium (WebView2/Blink class) and WebKit
(WKWebView/WebKitGTK class), performs axe WCAG 2 A/AA audits, checks keyboard
reachability and accessible names, verifies same-origin request and CSP rules,
and captures pseudo-locale, RTL, and CJK baseline screenshots in
`web/tests/screenshots/`. Inputs use native text controls without custom key
interception so IME composition and bidi editing remain platform-native; every
interactive control also carries a contextual help link to its documentation
anchor.

The Tauri v2 shell lives in `src-tauri/` and is excluded from the Rust workspace
so Linux CI does not require WebKitGTK development packages. Build it on a
desktop with Tauri prerequisites:

```sh
cargo build --manifest-path crates/net-ui/src-tauri/Cargo.toml
```

Its configuration pins a strict CSP (IPC only to the local net-api bridge),
registers `p2p://` deep links, wires a connection-state tray/menu-bar icon and
system notifications, and strictly narrows the capability set.

`netd --web` serves the same embedded bundle on `127.0.0.1:<port>` and exposes
the authenticated JSON bridge described above. The web server is disabled by
default.
