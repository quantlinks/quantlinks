# netctl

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
netctl config plan --expected-generation 0 --desired '[network]\nmax_peers = 32\n'
netctl --confirm config apply --expected-generation 0 \
  --desired '[network]\nmax_peers = 32\n' --idempotency-key apply-1
netctl --confirm emergency-stop --reason "operator test" --idempotency-key em-1
netctl logs --max-lines 100
netctl events --after-sequence 0
netctl completion bash
```

`config apply`, `workload-action`, `emergency-stop`, and `doctor --repair`
require explicit `--confirm` (or `--yes`). Structured errors exit with stable
codes: usage/confirmation `2`, connection/credentials `3`, API errors `4`,
authorization `5`.
