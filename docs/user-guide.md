# User guide

This guide summarizes day-to-day use through the shared desktop/web control
plane and `netctl`. For a step-by-step walkthrough of every app workflow and
control label, see [Using the app](app-guide.md) and the pinned in-app
[control-plane guide](../crates/net-ui/web/docs/ui-guide.md). For installation see
[install.md](install.md); for services and recovery see
[operator-guide.md](operator-guide.md).

## Identity, roles, and restrictions

A node has one post-quantum identity (`did:key`, ML-DSA-87) and uses suite v1
(ML-KEM-1024 session establishment, AES-256-GCM, SHA-384/512, HKDF-SHA384).

| Role | Use | Key and surface restrictions |
| --- | --- | --- |
| `desktop` | Workstation control plane | Node + optional user identity key; all surfaces and workloads |
| `headless-relay` | Server/relay appliance | Node key only; no Tauri desktop shell, plugins, media, or site backend; loopback web admin (`--web`) remains available |
| `appliance` | Fixed-function managed node | Same surface set as headless-relay |
| `field-relay` | E0 constrained-site relay | Node key only; E0 parcel surface only; requires signed spectrum policy to transmit |
| `ci` | Ephemeral test node | No persisted identity; control-plane API only |

See [roles.md](roles.md) for the full role/surface/workload matrix and
[identity-guide.md](identity-guide.md) for keys, recovery, and delegation.

## Start and connect

Launch the desktop app against a running node, or start a local loopback web
admin:

```sh
# Desktop shell (matches the shell's default state dir and role unless flags are passed)
netd --role desktop --state-dir "$HOME/.local/share/quantlinks"
quantlinks-desktop --state-dir "$HOME/.local/share/quantlinks" --role desktop

# Loopback web admin
netd --role desktop --state-dir "$HOME/.local/share/quantlinks" \
  --web --web-port 9443
```

The web admin binds loopback only, is disabled by default, and writes a
user-private session file (`netd-session.json`) containing the per-launch
bearer token and scoped admin/read-only chains. Open
`http://127.0.0.1:9443/#token=<bearer_token>` with the token from that file
(the [Using the app](app-guide.md#printing-the-web-admin-url) guide has
copy-paste POSIX and PowerShell snippets that print the authenticated URL);
the token is consumed from the URL fragment into memory and stripped from the
address bar. The renderer never holds keys or tokens; all calls use the local
`net-api` boundary with Host/Origin/token checks and no cookie sessions.
Installed desktop and service packages launch through the platform app entry
or service manager (systemd, LaunchDaemon/`SMAppService`, or the Windows SCM
service); print the loopback web-admin URL from the user-private session file
with the helper in the [Using the app](app-guide.md#printing-the-web-admin-url) guide.

For a self-contained two-node example, see the
[two-node walkthrough](two-node-tutorial.md).

## What you can do from the control plane

- **Setup:** three-step guided first-run wizard for node identity/key handles,
  network mode, storage path, VPN controls, plan review with optional advanced
  TOML diff, and QR pairing link.
- **Overview:** read the live connection dashboard (connection state, peers,
  latency, Tx/Rx throughput, encryption/tunnel health), quick VPN controls with
  plan/confirm/apply, port/NAT/reachability diagnostics, role/preset/
  generation/envelope/queue/airtime/suite/contact-window/duty-cycle/provenance,
  and per-path RTT; **Refresh** reloads live state. A dismissible setup guide
  tracks role confirmation, a read-only **Check connection** run, adding a
  contact, and sending a message. The **Privacy and sharing summary** links to existing
  controls for telemetry, the VPN kill switch, routing profile, DHT, resolver,
  and support sharing without changing any setting.
- **Connect:** choose Fast transfer, Private browse, Anonymous, LAN mesh,
  Field, or Deep space after reviewing its protection and exposure statement.
  Selecting a preset plans a typed change; apply requires diff review and
  explicit confirmation.
- **Messages:** send cross-envelope messages automatically (E0
  store-and-forward parcels or E1–E3 direct streams). The surface lists
  per-peer conversations with unread counts, shows local identity and
  store-forward usage/location/expiry, and groups thread history with
  timestamps, delivery/read status, replies, search, presence/typing status,
  and drag-and-drop file sharing with progress bars and inline image/text
  previews. Transport exchange is configured under `[messaging]` /
  `[store_forward]` in Settings (daemon restart required for messaging
  transport changes).
- **Contacts:** maintain an address book in **People**, share a
  `p2p://contact` link, view your own safety number, add contacts from links or
  identifiers, compare a contact's safety number, mark verification locally,
  block/unblock, jump to Messages with a destination prefilled, and inspect a
  contact's **Profile** for signed
  service descriptors (chat, file transfer, hosted share links, media, VPN,
  plugins) advertised through the peer/DHT layer. **Refresh services** updates
  local and cached descriptors; expired descriptors are hidden. Contacts,
  verification labels, and blocks are local reminders only: they grant no
  capabilities and do not replace network-level policy. Review pending capability delegations as effect
  previews with provenance chain, scoped capabilities, expiry, and a developer
  disclosure for encodings/CIDs/byte ranges. **Revoke this delegation** blocks
  future use immediately. Raw tokens are never displayed.
- **Transfers, Sites, Media, Plugins:** inspect supervised workloads with
  lifecycle state, terminal cause, restart count, site alias provenance, media
  session events, and plugin token/fuel/memory/disk accounting. Lifecycle
  actions use `netctl workload-action`.
- **Network:** view effective network/routing/resolver/VPN keys with
  provenance; stage `vpn.kill_switch`; save/load/delete named **connection
  profiles** as locally stored TOML patches that still require plan, diff
  review, confirmation, and apply; use an explicitly confirmed emergency
  stop (idempotent, restores host network state, preserves identity and
  airtime/regulatory ledgers); and edit the desired TOML patch through
  **Plan → review → confirm → Apply**.
- **Policy:** read suite status and effective policy/policy-key provenance.
  Child policy layers may only restrict lower layers.
- **Resilience:** view effective resilience/contact-plan/store-forward
  settings, contact window, airtime state, and transfer delivery estimates.
  See [constrained-guide.md](constrained-guide.md).
- **Diagnostics:** bounded qlog/log viewer, link budget, resolver leak test,
  redacted support-bundle prepare/review/write, doctor inspect/repair, signed
  update plan/apply (local manifest/path or allowlisted URLs), telemetry
  consent grant/revoke (owner step-up plus expiry), telemetry ingest status,
  support-inbox invite/reader/share/submit/list/agent-read controls,
  delegation enqueue/revoke, fast-path rendezvous and tunnel,
  mesh-path, resource-transfer, and radio-modem cards, aggregate service/OS
  metrics, and optional service probes. See
  [observability-guide.md](observability-guide.md),
  [update-signing.md](update-signing.md), and
  [radio-hardware.md](radio-hardware.md).
- **Settings:** schema-driven forms for every configuration field showing
  description, default, constraints, effective value, and provenance chain.
  Editing stages a proposal in memory; **Stage settings preview** writes a
  typed TOML patch into Network. Nothing is applied until Network Plan, diff
  review, and confirmation. See [settings-reference.md](settings-reference.md).
- **Docs:** versioned in-app documentation pinned to build anchors with
  contextual help links on every control.

## Plan, confirm, and apply

Every configuration mutation in the UI uses the same safety flow:

1. Stage or edit desired TOML (Connect preset, Settings, kill switch, or the
   Network draft).
2. Select **Plan configuration** to fetch a typed diff, predicted airtime
   impact, affected envelopes, torn-down sessions/tunnels, and suite/contact
   plan implications.
3. Review the diff and check **I reviewed the plan and confirm applying it.**
4. Select **Apply configuration** with the expected generation and an
   idempotency key; stale plans fail rather than overwriting newer
   configuration.

Editing desired TOML, changing the preset, or toggling the kill switch after
planning invalidates the displayed plan; plan again and confirm. Support
bundle writes, doctor repair, update apply, and emergency stop have their own
distinct confirmation checkboxes.

## Common CLI workflows

`netctl` reads defaults from `--state-dir`, `--role`, `--socket`, and
`--session-file`; `--json` emits machine-readable output. Mutating actions
require `--confirm`/`--yes`. See [cli-reference.md](cli-reference.md) for every
command.

```sh
# Status and diagnostics
netctl --state-dir "$STATE" --role desktop status --json
netctl --state-dir "$STATE" --role desktop doctor --json
netctl --state-dir "$STATE" --role desktop logs --max-lines 200
netctl --state-dir "$STATE" --role desktop events --after-sequence 0
netctl --state-dir "$STATE" --role desktop diagnostics --json

# Config/policy provenance and plan/apply
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop policy explain
netctl --state-dir "$STATE" --role desktop crypto status
netctl --state-dir "$STATE" --role desktop resilience explain
netctl --state-dir "$STATE" --role desktop config plan --expected-generation 0 \
  --patch patch.toml --json
netctl --state-dir "$STATE" --role desktop config apply --expected-generation 0 \
  --patch patch.toml --confirm

# Workloads, peers, requests, and network
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop peers --json
netctl --state-dir "$STATE" --role desktop requests --json
netctl --state-dir "$STATE" --role desktop network --json
netctl --state-dir "$STATE" --role desktop leak-test --json
netctl --state-dir "$STATE" --role desktop emergency-stop --reason "operator" --confirm

# Messaging
netctl --state-dir "$STATE" --role desktop send-message \
  --to <destination> --body "hello" --expires-in 3600
netctl --state-dir "$STATE" --role desktop messages --json

# Signed update plan/apply
netctl --state-dir "$STATE" --role desktop update plan --manifest signed-manifest.json --json
netctl --state-dir "$STATE" --role desktop update apply --manifest signed-manifest.json \
  --artifact quantlinks.tar.gz --confirm

# Telemetry consent and support inbox
netctl --state-dir "$STATE" --role desktop --confirm telemetry grant \
  --public-publish --fields protocol_version,platform_family \
  --expires-at-ms 1800000000000 --step-up \
  --authorization-expires-at-ms 1800000000000
netctl --state-dir "$STATE" --role desktop telemetry revoke
netctl --state-dir "$STATE" --role desktop support-inbox list-bundles \
  --reader <READER_HEX> --json

# Workspace, DNS, and plugins
netctl --state-dir "$STATE" --role desktop workspace contact upsert <PEER> \
  --petname alice
netctl --state-dir "$STATE" --role desktop workspace profile save Travel \
  --toml "$(cat travel.toml)"
netctl --state-dir "$STATE" --role desktop dns update \
  --blocklist "ads.example" --allowlist "cdn.example"
netctl --state-dir "$STATE" --role desktop --confirm plugins install \
  --manifest plugin.toml --wasm plugin.wasm --token-chain <HEX>
```

Use `netctl help` and [cli-reference.md](cli-reference.md) for flags; see
also [programs.md](programs.md). `netctl --help` prints the command list.

## Privacy and safety defaults

- Telemetry is disabled by default; optional OTLP export only sends to an
  explicitly configured endpoint and is redacted. Private export/public
  publication requires a separate owner-scoped step-up consent grant with
  expiry and can be revoked immediately.
- The renderer is unprivileged and never sees raw keys, token values, or
  session chains. Web admin is loopback-only and off by default.
- Support bundles are redacted locally, previewed with a digest and redaction
  counts, and written only after reviewer + digest + explicit confirmation.
- Support inbox invites and reader grants are scoped (`list`, `read`,
  `respond`, `delete`), expiring, and revocable; bundle content is untrusted
  and never authorizes tool calls by itself.
- Relay, gateway, DHT, bootstrap, update-server, and telemetry-collector roles
  are optional self-hosted roles; direct zero-gateway operation is supported.
- Emergency stop aborts transfers, tears down tunnels, unannounces, restores
  host routing/resolver/firewall, clears the transmit queue, and preserves
  identity and airtime/regulatory ledgers.
- Raw session files, tokens, private keys, and plaintext payloads must never be
  exported or shared. See [security policy](../SECURITY.md),
  [threat-model.md](threat-model.md), and [limits.md](limits.md).

## Where to go next

- [app-guide.md](app-guide.md) — step-by-step app walkthrough with exact labels
- [configuration-guide.md](configuration-guide.md) — config layers, policy, and references
- [settings-reference.md](settings-reference.md) — every setting and restriction
- [features.md](features.md) — feature catalog and status
- [operator-guide.md](operator-guide.md) — headless roles, services, updates, recovery
- [troubleshooting.md](troubleshooting.md) — diagnostics and common failures
