# quantlinks-netctl

`netctl` is the thin, unprivileged management CLI over `netd`'s local
socket/Named Pipe `net-api` surface. It performs no privileged logic; every
command maps to an API RPC and uses the `net-api` message schema for JSON output.

## Connection and session token flow

1. `netd` writes a user-only session file (`0600` on Unix, normally
   `<state-dir>/netd-session.json`) containing the per-launch bearer token and
   admin/read-only session chains.
2. `netctl` connects to the local socket/Named Pipe, checks the daemon peer
   credentials, and sends the bearer token with each request. Read-only calls
   use the attenuated `session:read` chain; planning/mutations use the admin
   chain.
3. Token and chain material is never printed or included in `Debug` output.

Global options may appear before or after a command:

```sh
netctl --state-dir quantlinks-state status
netctl --json --socket /path/to/netd-headless-relay.sock \
  --session-file /path/to/netd-session.json config explain
netctl config plan --expected-generation 0 --desired $'[network]\nmax_peers = 32'
netctl --confirm config apply --expected-generation 0 \
  --desired $'[network]\nmax_peers = 32' --idempotency-key apply-1
netctl --confirm emergency-stop --reason "operator test" --idempotency-key em-1
netctl logs --max-lines 100
netctl events --after-sequence 0
netctl completion bash
```

`netctl` also exposes schema-driven `net-api` control actions:

- `telemetry grant --confirm --step-up ...` and `telemetry revoke`
- `support-bundle prepare` / `support-bundle write --confirm --reviewer X --expected-digest HEX`
- `support-inbox invite|authorize-reader|revoke-reader|list-bundles|read-bundle`
- `messages`, `mark-messages-read --id ID`, `send-message --to DEST --body TEXT [--expires-in SECS]`,
  `transmit-messages`, and `ingest-message-frames`
- `radio status`, `workloads`, `workload-action`, `operation`, `diagnostics`,
  `doctor [--repair --confirm]`, `revoke-delegation --confirm`,
  `emergency-stop --confirm`, `completion bash|zsh|fish|powershell`, and
  `help`

`config apply`, `update apply`, `telemetry grant`, `support-bundle write`,
`workload-action`, `emergency-stop`, `doctor --repair`, and
`revoke-delegation` require explicit `--confirm` (or `--yes`). Structured errors
exit with stable codes: internal `1`, usage/confirmation `2`,
connection/credentials `3`, API errors `4`, authorization `5`. See
`docs/cli-reference.md` and `docs/app-guide.md` for full usage.
