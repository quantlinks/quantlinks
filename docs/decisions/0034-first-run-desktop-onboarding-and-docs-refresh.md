# 0034 — First-run desktop onboarding and docs refresh

- **Status:** accepted
- **Date:** 2026-12-25
- **Deciders:** maintainers / owner

## Context

Getting the app working required users to understand the daemon/shell split,
choose a state directory, and start `netd` manually before launching the
desktop shell. Users reported that first-run setup was too complex. The docs
compensated with several parallel startup paths, long command listings in the
quick start and README, and repeated prototype/alpha warnings, while the
generated docs site had become visually dated and dense.

The desktop shell already fell back to a relative `quantlinks-state` directory
when launched from an app icon, which is not a stable per-user location and can
be unwritable depending on the launch working directory. Packaging also installs
separate always-on relay services that are not the user's personal node.

## Decision

### Desktop personal node

- When `quantlinks-desktop` is launched without `--state-dir`, `--role`, or
  `--session-file`, it resolves a per-user data directory:
  - Linux: `$XDG_DATA_HOME/quantlinks` (falling back to `~/.local/share/quantlinks`)
  - macOS: `~/Library/Application Support/quantlinks`
  - Windows: `%LOCALAPPDATA%\quantlinks` (falling back to the user profile)
- The shell reuses a reachable node in that directory and otherwise starts the
  sibling `netd --role desktop --state-dir <dir>` as its own child, waiting for
  readiness before opening the control plane. Only the child started by the
  shell is terminated when the shell exits.
- Explicit `--state-dir`, `--role`, or `--session-file` flags disable automatic
  startup and preserve the existing connect-to-the-node-you-started behavior.
- Installed system service units remain separate always-on relay roles; the
  desktop app does not depend on them.

### Documentation and website

- Remove prototype, alpha, and security-audit status notices and badges from
  user-facing documentation and the generated site. Keep substantive limits,
  threat-model, and security-policy references intact.
- Make the quick start a short linear path: install, open the app and finish
  guided setup, add a peer, send a message or file. Move advanced CLI, headless,
  web-admin, configuration, and verification material into the existing guides.
- Refresh the static docs theme (header, sidebar, content layout, typography,
  code blocks, tables, hero, locale chooser, responsive behavior) and add
  callout syntax (`> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, `> [!IMPORTANT]`)
  plus `/` and `Cmd/Ctrl+K` search focus shortcuts.
- Reject project-status notices in user-facing Markdown and generated pages via
  the docs link checker; historical ADRs remain exempt.

## Consequences

### Positive

- A default desktop install can be opened and used without a terminal; users can
  still opt into a manually managed node with explicit flags.
- Documentation has one obvious first-run path and less duplicated setup text.
- The website remains a self-contained static artifact with improved
  readability, navigation, and accessibility.

### Negative / costs

- Users running the shell with explicit flags still need to start `netd`
  themselves, as before.
- If the shell crashes without a clean exit, its personal node may keep running;
  the next launch reuses it, and the node remains scoped to the user account.
- Theme and layout changes need Playwright/axe review across locales and themes.
