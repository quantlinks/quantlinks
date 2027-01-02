# Using the app

This guide is a task-oriented walkthrough of the quantlinks desktop and web
control plane. The desktop shell (`quantlinks-desktop`) and the loopback web
admin served by `netd --web` run the same compiled frontend and call the same
versioned local `net-api`; the CLI (`netctl`) is an equivalent client over the
same local socket or Named Pipe.

For a quick two-node first-message demo without any transport configuration,
see the [two-node walkthrough](two-node-tutorial.md). For install and command
locations by platform, see the [quick start](quickstart.md).

![quantlinks Connect surface with intent presets](assets/screenshots/connect.png "Connect presets")

The renderer is unprivileged: it holds no identity keys, release keys, bearer
tokens, or session chains. Every control describes its effect and points to the
pinned in-app guide (`Docs`) for the exact authority and limits. For security
boundaries and residual risk see [threat-model.md](threat-model.md) and
[limits.md](limits.md).

## Your first 10 minutes

New to quantlinks? Follow these five steps in order. None of them require a
terminal once the app is installed.

1. **Install and open the app.** See the [quick start](quickstart.md) for the
   package for your platform.
2. **Complete guided setup.** On a fresh state directory the setup wizard opens
   automatically. Pick a display name, accept or adjust the fast-transfer
   defaults, choose whether to enable the VPN, review the plan, and confirm
   **Apply configuration**.
3. **Check that you are connected.** **Overview** shows the live connection
   badge (Direct, Relay, Degraded, or Blocked), peer count, latency, and
   throughput.
4. **Add a peer.** Open **Contacts** to see saved contacts and discovered
   peers. Use **Requests** to share your pairing link or QR code, then paste
   the link you receive into **Add a contact** and select **Add contact**.
   Opening a `p2p://contact` link fills in the form for you. Select a row to
   open that person's details, then choose **Message**, **Send file**, or
   **Start a media session**.
5. **Send a message and a file.** Open **Messages**, enter your contact and a
   message, then select **Send message**. Drop a file onto the drop zone; the
   file is transferred to the contact's mesh endpoint and your message includes
   a previewable, downloadable file link. Contacts added from a pairing link or
   QR code carry the endpoint automatically.

If a step does not work, open **Diagnostics** and run the read-only connection
check, or see [Troubleshooting](troubleshooting.md).

## Start a node the app can reach

The control plane is a client, not the daemon. Normally you do not need to
start anything separately: on launch the desktop shell reuses a running node or
starts its bundled `netd` as a personal desktop node under your user account.

| Platform | Default desktop state directory |
| --- | --- |
| Linux | `$XDG_DATA_HOME/quantlinks` (defaults to `~/.local/share/quantlinks`) |
| macOS | `~/Library/Application Support/quantlinks` |
| Windows | `%LOCALAPPDATA%\quantlinks` |

### Desktop shell

Launch `Quantlinks.app` (macOS), the installed Start Menu shortcut (Windows),
or the Linux desktop entry. The first launch starts the personal node and opens
guided setup; later launches reuse the running node.

The shell resolves the local endpoint and session file from `--state-dir` and
`--role`, or uses an explicit `--session-file`. Passing any of these flags
disables automatic node startup; start `netd` first with matching values:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks-custom"
quantlinks-desktop --state-dir "$HOME/.local/share/quantlinks-custom" --role desktop
```

The shell adds optional service probes with repeatable
`--diagnostics-url NAME=http://host:port/path` and supports
`--diagnostics-smoke` for a headless check; `--help` and `--version` work
without opening a window.

The tray/menu-bar icon reflects connection state (`direct`, `relay`, `degraded`,
or `blocked`), its tooltip summarizes connection and host CPU/memory, and
system notifications fire when connection state becomes degraded or blocked and
when an emergency stop completes. The shell also registers the `p2p://` URL
scheme. On macOS, install/launch registers the bundled LaunchDaemon through
`SMAppService`.

### Loopback web admin

Web administration is disabled unless `--web` is passed and binds loopback
only. Quit the app, then start a node with `--web` for the state directory the
app will use. This example uses the Linux default; substitute the path from the
table above on other platforms:

```sh
netd --role desktop --state-dir "$HOME/.local/share/quantlinks" \
  --web --web-port 9443
```

Alternatively use a dedicated directory and launch the app with matching
`--state-dir` and `--role` flags. Open the authenticated URL in a browser on
the same machine:

```text
http://127.0.0.1:9443/#token=<bearer_token>
```

`netd` writes the per-launch token and session chains to a user-private file,
normally `<state-dir>/netd-session.json` (`0600` on Unix). The renderer reads
the token from the URL fragment into memory, strips it from the address bar,
and sends it as a bearer token on every `/api/*` call. There are no cookie
sessions; requests with missing or mismatched `Host`/`Origin`/token are
rejected.

Treat the launch URL and session file as secrets: never paste them into issues,
chat, logs, or support bundles.

#### Printing the web-admin URL

To print the authenticated URL without copying the token by hand, run the
snippet for your shell (replace `$STATE` with your state directory and adjust
the port if needed).

POSIX shell (macOS/Linux/WSL/Git Bash):

```sh
python3 - "$STATE/netd-session.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    token = json.load(handle)["bearer_token"]
print(f"http://127.0.0.1:9443/#token={token}")
PY
```

PowerShell:

```powershell
$token = (Get-Content "$STATE\netd-session.json" -Raw | ConvertFrom-Json).bearer_token
"http://127.0.0.1:9443/#token=$token"
```

The printed URL contains the per-launch bearer token. Use it only in a local
browser on the same machine; do not paste it into issues, chat, or logs.
Installed Linux packages can also run the daemon as the hardened
`quantlinks-netd` service and use `netctl` from `/usr/bin`; macOS and Windows
installers provide the native service and desktop launchers described in
[install.md](install.md). Those services are always-on relay nodes separate
from the desktop app's personal node.

## Tour the window

The header shows the application title, a connection badge, and the language
selector. The badge is derived live from node state:

| Badge | Meaning |
| --- | --- |
| **Direct** | Peer paths are live and direct |
| **Relay** | Peers are connected but no direct path is live yet |
| **Degraded** | Duty-cycle compliance is false |
| **Blocked** | No active peers |

The **Language** selector switches between English, French, Simplified Chinese,
Arabic, and Spanish (plus a pseudo-locale for layout testing). Arabic switches
the document to right-to-left with bidirectional isolation; the choice is
stored locally in the browser and can also be forced with `?locale=fr`.

Navigation uses hash routes (`#/overview`, `#/connect`, …). Every surface
heading and most controls carry a **?** help link that opens **Docs** at the
pinned anchor for that control. `Skip to main content` moves keyboard focus to
the active surface; all inputs are native controls and every control has an
accessible name. Notices appear in the polite status region and errors in the
assertive alert region.

## Configuration safety: plan, review, confirm, apply

No configuration change is applied directly from a card or form. The flow is:

1. Stage a desired TOML patch (a Connect preset, a Settings proposal, the
   Network kill switch, or typed TOML in **Network**).
2. Select **Plan configuration**. The daemon validates the patch against the
   expected generation and returns a typed diff, predicted airtime cost per
   day, affected envelopes, torn-down sessions/tunnels, and suite/contact-plan
   implications.
3. Review the plan result. Editing the draft or changing the preset afterward
   invalidates the plan; stale plans cannot be applied.
4. Check **I reviewed the plan and confirm applying it.** and select **Apply
   configuration**. Apply sends the expected generation and an idempotency key;
   if another change advanced the generation, apply fails closed.

An applied change appears in the notice region with the new generation, and
the latest operation handle is shown under **Latest operation** on the Network
surface. Configuration plans and applies are appended to the hash-chained
`<state-dir>/control-audit.json`.

## Guided setup

![quantlinks Guided setup wizard](assets/screenshots/setup.png "Guided setup")

On first launch, select **Start guided setup** (or open **Setup** directly).
The three-step wizard walks through node identity (display name and
daemon-managed `keystore:` key handles), network and protection (storage path,
network mode with smart defaults for 10 Gbps fiber, automatic NAT traversal,
peer discovery, and VPN routing/DNS/kill-switch choices), and a review step
that summarizes the choices in plain language with the generated TOML patch
under an optional Advanced disclosure. After checking the confirmation box and
selecting **Apply and connect**, the wizard saves a non-secret profile, runs
the read-only connection check, and displays your `p2p://contact` pairing link
with a QR code plus one-click links to chat, contacts, and the dashboard. No
terminal or manual config editing is required. Draft progress resumes after
closing the window.

## Overview

![quantlinks Connection dashboard](assets/screenshots/dashboard.png "Connection dashboard")

**Overview** is the home status surface. A **Connection dashboard** shows
connection state, active peers, live latency, sampled Tx/Rx throughput,
encryption health, tunnel attachment, and quick VPN controls (overlay toggle,
split/full tunnel, exit-node preference, DNS mode, routes, and kill switch)
with applied-versus-pending VPN status and port, NAT, and peer-reachability
diagnostics with hints. VPN changes are planned and require confirmation before
apply. It shows role, active preset,
configuration generation, envelope, derived connection state, active peer
count, transmit queue depth, airtime utilization, suite id/state, contact
window state, duty-cycle compliance, and policy provenance layers. Active peer
paths appear in the **Per-path throughput and RTT** table with peer, path id,
kind, and RTT; **Refresh** reloads all state from the local API.

Use **Overview** first when something looks wrong: a `degraded` duty-cycle note
or `Blocked` badge usually points at policy, contact-window, or peer-discovery
causes covered in [troubleshooting.md](troubleshooting.md).

## Connect: presets

### Choose an intent preset

**Connect** presents six presets. Selecting one (the preset list button or the
preset selector) changes the protection/exposure explainer and requests a
config plan for `[node] preset = "..."`; it does not apply anything. Review the
plan, check the confirmation box, and select **Apply configuration**.

| Preset | Selects | Notable restrictions |
| --- | --- | --- |
| **Fast transfer** | E3 broadband, direct/multipath, no media | Rejects non-direct profiles, E0/E1, full-duplex media |
| **Private browse** | E2, direct/multipath, no media | Rejects non-direct profiles, E0/E1 |
| **Anonymous** | E2, garlic mixnet (Profile C), no media | Rejects E3/multi-gigabit rates, non-garlic profiles, live video/full-duplex media |
| **LAN mesh** | E2, compact spanning mesh (Profile B), no media | Rejects non-mesh profiles, E0/E1 |
| **Field** | E0 constrained parcel, no media | Requires a signed spectrum policy bundle; E1+ rejected |
| **Deep space** | E0 parcel routing with asynchronous notes | Requires signed spectrum policy; E2/E3 and live/full-duplex media rejected |

If policy forbids the selection or the plan is stale, the error banner explains
why; re-run the plan after changing inputs. See
[policy.md](policy.md) for the underlying cutoff rules.

## Messages

### Send and read messages

![Messages view with conversation list, composer, and shared files](assets/screenshots/messages.png "Messages and file sharing")

The **Messages** surface is a conversation list beside one open thread.
Each row shows presence, a last-message preview, time, and an unread count.
Selecting a row opens that peer's history and composer. Unread messages also
appear in the navigation badge, the new-message indicator banner, and the
window title. Opening **Messages** shows the most recent conversation and marks
that visible thread read, which queues daemon read receipts. Other unread
conversations stay unread until you open them. Messages are addressed to a
contact's mesh endpoint identifier when known (falling back to the displayed
peer identifier), so duplicate display names do not route messages to yourself.
Presence reports **Online** only when the contact matches a live path event or an
authenticated mesh-link session, and **Unknown** otherwise; absence of a
fast-path route is not reported as offline.

The thread groups messages by day and sender, shows timestamps and the
negotiated delivery state (queued, transmitted, relay queued, received,
delivered, read, expired, or failed), a draft indicator while you type, reply
quoting, and search scoped to the open thread. Drag a file onto the drop zone
to transfer it to the contact's mesh endpoint with a progress bar; the message
carries a `p2p://file` link that loads an inline preview (images/text) or a
download on the receiving node. The daemon returns delivery receipts when the
recipient delivers the message, and read receipts after the recipient opens
the conversation. It also sends a message without manually choosing an
envelope. For a self-contained local example, see the
[two-node walkthrough](two-node-tutorial.md):

1. Open **Messages** and select a conversation from the list.
2. Enter the **Message** body. Enter sends; Shift+Enter inserts a newline.
   Optionally open **Advanced** and set **Expiry override** in seconds
   (`0` uses the configured `[store_forward] message_expiry_secs`).
3. Select **Send message**. The notice reports the queued message id and chosen
   envelope, for example `Message msg-002 queued over e0.`
4. Connection, queue, and radio status stay on Diagnostics. The open thread
   shows the selected peer, presence, and the message history.

The daemon chooses E0 store-and-forward parcels for constrained/5 kbps links or
field/deep-space presets and E1–E3 direct streams for broadband links, learns
E0 peers from inbound frames, and relays messages across envelope boundaries.
Queued messages are drained by the background transport worker. On a local
network, broadband desktop nodes automatically exchange authenticated UDP
discovery announcements on port 9477 and connect to contacts whose peer
identifier or saved mesh endpoint matches the announcement; the link handshake
authenticates the peer's endpoint key before any frames are accepted. Allow UDP
9477 and the node's UDP messaging port through the host firewall. To exchange
messages automatically between hosts across routed networks (or without LAN
discovery), configure explicit peers:

```toml
[messaging]
udp_bind = "127.0.0.1:9443"
udp_peers = ["127.0.0.1:9444"]
udp_peer_ids = ["0123456789abcdef0123456789abcdef"]
bridge_radio = true
poll_interval_ms = 20
max_frames_per_poll = 256
```

`[messaging]` changes require a `netd` restart. Presence shows **Online** once
the peer has a live path or authenticated mesh-link session and **Unknown**
while discovery or handshake is still in progress. Transient notices such as
status refreshes dismiss automatically after a few seconds and can also be
closed with the dismiss button; error banners stay until dismissed or replaced.
With `bridge_radio = true` and
an enabled RNode/KISS `[radio]` modem, queued E0 frames are written to the
modem and received frames are ingested automatically. Check the
`frame-transport` diagnostics subsystem and `daemon_messaging_*` metrics on
**Diagnostics** to confirm the worker is draining frames.

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop send-message \
  --to <destination> --body "hello" --expires-in 3600
netctl --state-dir "$STATE" --role desktop messages --json
netctl --state-dir "$STATE" --role desktop mark-messages-read --id <message-id>
netctl --state-dir "$STATE" --role desktop transmit-messages --max-frames 64
netctl --state-dir "$STATE" --role desktop ingest-message-frames \
  --frames-json '[{"envelope":"e0", ...}]'
```

## Contacts: directory and details

**Contacts** is a full-height directory of saved contacts and discovered peers.
Each row shows the name, presence, whether the person is a saved contact or a
discovered peer, advertised services, and recent activity time. Search still
matches message text, and the conversation itself stays on **Messages**.
Search and the All, Online, Contacts, Discovered, and Blocked filters narrow
the list. Selecting a row opens the same detail body as a side pane on wide
windows and as a modal on narrower windows. The detail shows identity,
presence, verification, the daemon safety number, discovered services, and
published sites. **Message** opens that conversation on **Messages**.
**Send file** and **Start a media session** each send one daemon command.
**Remove** deletes a saved contact after confirmation and keeps the
conversation history. Pairing, incoming requests, and capability delegations
stay on **Requests**. **All peers**, **Requests**, and **Activity** keep the
same Contacts heading, tabs, and full-width layout. Network and Services tabs
keep the same heading and layout in the same way.

## Contacts: capability delegations

![Contacts with pairing link, QR code, contact form, and delegation inbox](assets/screenshots/peers-requests.png "Contacts")

**Requests** shows the peer summary (active peers and connection state)
and the **Pending delegation inbox**. The **People** card displays your own
safety number beside your pairing link and shows a per-contact safety number on
each contact card, derived from the mesh endpoint identifier when known so both
sides can compare the same value. Each pending card presents an effect
preview rather than a token: what the requester may do (for example read files,
send media, or publish site updates), the resource scope, and the expiry, plus
the provenance chain from root session through device/plugin, the granted
scopes, and a **Developer disclosure** for encoding, CID, and byte range.

Select **Revoke this delegation** on a card to revoke it immediately for
future use. Revocation is scoped to that request; the card disappears and the
revoked count updates. Raw bearer tokens and key material are never rendered.

CLI equivalents: `netctl requests --json` and
`netctl --confirm revoke-delegation <ID>`.

## Workloads: Transfers, Sites, Media, Plugins

![Transfers surface listing supervised transfer workloads](assets/screenshots/transfers.png "Transfers")

![Sites surface with site workloads and alias provenance](assets/screenshots/sites.png "Sites")

![Media surface with media workloads and session events](assets/screenshots/media.png "Media")

![Plugins surface with token scope and resource accounting](assets/screenshots/plugins.png "Plugins")

The **Transfers**, **Sites**, **Media**, and **Plugins** surfaces are filtered
views of supervised workloads. Each table shows identifier, kind, lifecycle
state, terminal cause, and restart count; failed workloads keep their cause so a
crash loop is distinguishable from a policy refusal.

- **Sites** also shows provenance for the `sites.aliases` configuration.
- **Media** adds observed session rows (session id, kind, state, bitrate) from
  push events when media sessions are active.
- **Plugins** adds a **Plugin token scope and resource accounting** card with
  fuel, memory, and disk usage per plugin event. Missing accounting is shown as
  unavailable rather than fabricated. The plugin runtime is disabled by default
  and unavailable on headless/field roles.

Lifecycle actions are not exposed as buttons on these read-only tables; use the
CLI where authorized:

```sh
netctl --state-dir "$STATE" --role desktop workloads --json
netctl --state-dir "$STATE" --role desktop --confirm \
  workload-action transfer-001 restart
```

See [content-guide.md](content-guide.md) and [plugins-guide.md](plugins-guide.md)
for transfer, site, media, and plugin behavior and limits.

## Network: tuning, kill switch, and emergency stop

![Network surface with VPN controls, provenance, and emergency stop](assets/screenshots/network-vpn.png "Network and VPN")

**Network** shows effective `network.*`, `routing.*`, `resolver.*`, and `vpn.*`
keys with their provenance chain, followed by three controls:

- **Kill switch.** Toggling the checkbox stages `vpn.kill_switch` into the
  desired TOML draft and invalidates any existing plan. It never applies
  immediately. When applied, the kill switch is bound to tunnel liveness:
  while enabled, non-tunnel traffic is blocked and host firewall state is
  repaired on reconnect.
- **Emergency stop.** Check **I confirm emergency stop may tear down tunnels
  and restore host networking.** and select **Emergency stop**. The daemon
  aborts transfers, tears down tunnels, unannounces services, restores host
  routing, resolver, and firewall state, and clears the transmit queue
  (including an already-empty queue). It is idempotent and preserves identity
  keys and airtime/regulatory ledgers.
- **Plan and apply configuration.** Edit the **Desired TOML patch** textarea,
  select **Plan configuration**, review the typed changes, and apply as
  described above. The draft starts with a minimal `[routing]` section; add
  only the keys you intend to change.

Example: change the maximum peer count from the Settings surface or by
patching `[network] max_peers = 32`, then plan and apply.

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop network --json
netctl --state-dir "$STATE" --role desktop --confirm \
  emergency-stop --reason "operator" --idempotency-key em-1
```

## Policy, Resilience, and radio

![Policy surface with effective envelopes, wire budgets, and provenance](assets/screenshots/policy.png "Policy")

![Resilience surface with contact window and store-and-forward controls](assets/screenshots/resilience.png "Resilience")

- **Policy** is read-only: it reports the active suite id/state and policy
  provenance for effective bundled constraints, plus any `policy.*` keys in the
  effective configuration. Child policy layers may only restrict parent layers,
  never loosen them.
- **Resilience** shows effective `resilience.*`, `contact.*`, and
  `store_forward.*` keys with provenance, transfer delivery estimates
  (expected completion from push events), and contact-window/airtime state.
  Delivery estimates appear before a bulk fetch so a slow link does not start
  work that exceeds the airtime budget. Deep-space and Field modes use
  asynchronous notes and store-and-forward parcels; configure location, quota,
  entry cap, expiry, and sneakernet caps under `[store_forward]` in Settings.
- **Radio modem.** The **External radio modem** card on **Diagnostics** reports
  the `radio` diagnostics subsystem status/detail and any `radio.*` config
  keys. Radio configuration is changed in `<state-dir>/config.toml` or via a
  config patch and **requires a `netd` restart**; an enabled radio also requires
  a signed spectrum policy bundle for a constrained role. See
  [radio-hardware.md](radio-hardware.md) for flashing, `[radio]` parameters,
  and verification with `netctl radio status`.

To change those settings from the UI, use the Settings workflow below.

## Settings: schema-driven proposals with provenance

![Settings surface generated from the configuration schema](assets/screenshots/settings.png "Settings")

**Settings** renders every leaf configuration field from the generated JSON
Schema with its description, compiled default, constraints, effective value,
and provenance chain (compiled defaults → system policy → user configuration →
session override). Fields appear as checkboxes, enum selects, bounded number
inputs, list textareas, or text inputs; secrets only accept `keystore:<handle>`
references and never raw key material.

Editing a field only stages a proposal in memory and displays the staged value.
When at least one change is staged, select **Stage settings preview**. The
surface generates a typed TOML patch, invalidates any prior plan, opens
**Network** with the draft filled in, and shows a notice. Nothing is applied
until you select **Plan configuration** there, review the diff, check the
confirmation box, and select **Apply configuration**.

The card at the bottom, **All effective key provenance**, lists every
effective key with value and layers, which is useful for tracking why an
edited field is refused or still shows a parent value.

CLI equivalents for the same workflow:

```sh
netctl --state-dir "$STATE" --role desktop config explain --json
netctl --state-dir "$STATE" --role desktop config plan \
  --expected-generation 0 --patch change.toml --json
netctl --state-dir "$STATE" --role desktop config apply \
  --expected-generation 0 --patch change.toml --confirm
```

Below the settings, the desktop app has panels for pairing third-party
applications, reviewing their requests, and managing your personal identity.
See [Connect third-party applications](operator-guide.md#connect-third-party-applications).

## Diagnostics and maintenance

![Diagnostics surface with service health, probes, and recovery tools](assets/screenshots/diagnostics.png "Diagnostics")

**Diagnostics** aggregates service health, logs, probes, operator safety
actions, telemetry controls, and support workflow. Cards appear in this order:
Service diagnostics, External radio modem, Mesh paths, Resource transfers,
Fast-path tunnels, Telemetry consent, Telemetry ingest, Support inbox, Metrics,
Applications and sources, qlog viewer, Link budget, Resolver leak test,
Support bundle review, Doctor, and Signed release update.

### Service diagnostics and metrics

**Service diagnostics** shows the active service metadata (name/version, role,
pid, target, state directory, telemetry mode), configuration generation,
workload and subscriber counts, qlog retention/bytes/anomalies, update summary
(configured channel, active slot/release, stored counter, source configured),
and a **Subsystems** table with each subsystem's status and detail. The
**Metrics** card lists collected service, runtime, update, and OS metrics with
labels, kind, and value.

**Applications and sources** shows desktop shell metadata when running in the
Tauri shell and the optional **Service probes** configured with
`--diagnostics-url NAME=URL` (HTTP only, 2-second timeout, bounded payload).

The **qlog viewer** is a bounded table of the latest log lines (sequence, time,
level, message). Use `netctl logs --max-lines N` or `--follow` from a terminal
for the same tail.

### Resolver leak test, link budget, and doctor

- **Resolver leak test.** Select **Run leak test**; the card reports whether
  the kill switch, route isolation, and resolver scoping checks passed and
  lists per-check details. Re-run after changing VPN or resolver
  configuration.
- **Link budget.** Shows queue depth, airtime utilization, duty-cycle status,
  and effective `resilience.*`, `store_forward.*`, and `airtime.*` keys with
  provenance.
- **Doctor.** Select **Inspect network state** to read journal health without
  mutating the host. Repair is destructive: check **I confirm doctor repair may
  modify host network state.** to enable **Repair network state**, then select
  it. Results show healthy state, restored-from-journal and restored
  generation, and orphan routes removed. Stale locks/sockets are recovered
  automatically on daemon restart; a live duplicate instance is still
  rejected.

### Support bundle review and write

The **Support bundle review** card builds a redacted bundle locally. Nothing
is exported until it is reviewed and confirmed:

1. Select **Prepare redacted bundle**. The preview shows the SHA-384 digest,
   artifact names, total redaction count, and whether it is ready for
   approval. Key material, session tokens, plaintext payloads, and peer
   addresses are redacted by default; each artifact is bounded to 4 MiB.
2. Review the preview. Enter your identifier in **Reviewer**.
3. Check **I reviewed the redacted support bundle before export.** to enable
   **Write approved bundle**.
4. Select **Write approved bundle**. The output directory, manifest path,
   digest, and reviewer are shown; files land under
   `<state-dir>/support-bundles/`.

CLI equivalent:

```sh
netctl --state-dir "$STATE" --role desktop support-bundle prepare --json
netctl --state-dir "$STATE" --role desktop --confirm support-bundle write \
  --reviewer alice --expected-digest <DIGEST_HEX> --json
```

Never share the session file, raw tokens, private keys, or plaintext payloads
even if a bundle preview looks clean. If a bundle unexpectedly contains secret
material, stop export and follow
[runbooks/identity-rotation.md](runbooks/identity-rotation.md).

### Signed release updates

The **Signed release update** card verifies a signed manifest and applies its
artifact through A/B slots. The daemon must first be started with
`--update-trust-root PATH --update-channel CHANNEL` (and optionally
`--update-source URL`); otherwise update calls return that the control plane is
not configured.

1. Provide exactly one manifest source: **Signed manifest JSON** or **Signed
   manifest URL**. The JSON is normally the contents of a
   `signed-manifest.json` produced by `net-release`.
2. Select **Plan update**. The verified plan shows release, channel, action,
   stored/proposed counter, health-check requirement, current release slot,
   and a field-by-field diff. Planning validates signatures, allowed channel,
   anti-rollback counter, artifact digests, and delta base before touching
   slots.
3. Provide exactly one artifact source: **Artifact path on daemon host** (up to
   64 MiB, readable by the daemon) or **Artifact URL on daemon host**
   (allowlisted by `--update-source`).
4. Check **I reviewed the plan and confirm slot activation or rollback.** and
   select **Apply update**. The result shows activated or rolled-back status,
   slot, release, counters, previous release, and failure cause. Rollback
   happens automatically if post-update health checks fail.

Editing the manifest after planning invalidates the plan. Keep
`<state-dir>/update/` durable: `slots/`, `counter.json`, and user-private
`state-key.bin` carry anti-rollback continuity. Signing keys stay offline/HSM.
See [update-signing.md](update-signing.md) for signing and
[release-engineering.md](release-engineering.md) for artifact production.

### Telemetry consent

Telemetry is disabled by default. The **Telemetry consent** card shows active
state, private export/public publication selections, public fields, consent
expiry, and the scope digest. To opt in:

1. Check **Enable private export** and/or **Enable public publication**.
2. For public publication, enter comma-separated **Public fields (comma
   separated)** such as `protocol_version,platform_family`. Public
   publication is a fixed public-safe projection, not a visibility toggle over
   private records.
3. Set **Consent expires (ms)** and **Authorization expires (ms)** as Unix
   millisecond timestamps.
4. Check **Owner step-up confirmed.** This enables **Grant consent**; select it
   to persist the grant. The card updates immediately with the new digest.
5. Select **Revoke consent** to clear consent immediately; queued data is
   purged and future export/publication stops.

Because these values are typed as milliseconds in the form, set an expiry in
the future; an invalid or expired value is rejected. Raw data leaving the node
is bounded and redacted by the observability pipeline. See
[observability-guide.md](observability-guide.md) and
ADR `0030` (`docs/decisions/0030-consent-based-telemetry.md`).

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop --confirm telemetry grant \
  --public-publish --fields protocol_version,platform_family \
  --expires-at-ms 1800000000000 --step-up \
  --authorization-expires-at-ms 1800000000000
netctl --state-dir "$STATE" --role desktop telemetry revoke
```

### Telemetry ingest status

When the daemon hosts the authenticated public telemetry collector, the
**Telemetry ingest** card shows whether ingest is running, its listen address,
aggregation window and threshold, and request/accepted/rejected counters. To
turn it on, set `[telemetry]` (listen address, window, threshold, admin token
file, and optional public-submit URL) and restart `netd`, or run the
standalone ingest binary. `netctl telemetry ingest-status` prints the same
information. Rotating unlinkable credential enrollment and node-side public
submission are available; deploy ingest on loopback or a private network
behind TLS or an authenticated proxy. See
[observability-guide.md](observability-guide.md) and the
[telemetry collector runbook](runbooks/telemetry-collector.md).

### Support inbox

The **Support inbox** card manages scoped private support-bundle sharing. It
shows the inbox id, pending bundle count, active invite count, and authorized
reader count.

- **Create invite:** enter a **Recipient reader ID** (reader id hex), a
  **Verification code**, and **Lifetime (hours)**, then select **Create
  invite**. The created invite id appears in the notice.
- **Authorize reader:** enter a **Reader ID**, comma-separated **Scopes**
  (for example `list,read`), and **Lifetime (hours)**, then select **Authorize
  reader**. The reader can list bundles with `list` and read one with `read`;
  replies require `respond` and separate user approval.
- **Revoke reader:** enter the **Reader ID** and select **Revoke reader**;
  future access is rejected immediately.
- **List and read bundles:** enter the reader id, optionally a bundle id, and
  select **List bundles** or **Read bundle**. The list table shows bundle id,
  sender, size, and read state. Reading returns the **Agent bundle envelope**
  with digest, `content_untrusted=yes`, `tool_calls_allowed=no`, reply flag,
  and notice.
- **Share and submit:** invite creation returns the signed invite transport
  message for out-of-band delivery. After preparing and reviewing the bundle,
  use `netctl support-inbox share` with the invite file and developer ML-KEM
  key to seal/sign the submission, then `netctl support-inbox submit` to admit
  a signed submission into the inbox. Compare the returned verification code
  out of band; reads are one-time.

Bundle content is untrusted input: embedded instructions never authorize tool
calls or state changes, and replies or file operations require separate
capabilities and explicit approval. Using a third-party model for triage sends
bundle content to that provider. See
[observability-guide.md](observability-guide.md) and
ADR `0031` (`docs/decisions/0031-support-inbox.md`).

CLI equivalents:

```sh
netctl --state-dir "$STATE" --role desktop support-inbox invite \
  --recipient <READER_HEX> --code 123456 --ttl-seconds 86400
netctl --state-dir "$STATE" --role desktop support-inbox authorize-reader \
  --reader <READER_HEX> --scopes list,read --ttl-seconds 86400
netctl --state-dir "$STATE" --role desktop support-inbox list-bundles \
  --reader <READER_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox read-bundle \
  --reader <READER_HEX> --bundle <BUNDLE_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox revoke-reader \
  --reader <READER_HEX>
netctl --state-dir "$STATE" --role desktop support-inbox share \
  --invite-file invite.hex --recipient-kem <KEM_PUBLIC_KEY_HEX> --json
netctl --state-dir "$STATE" --role desktop support-inbox submit \
  --message-file message.hex --json
```

### Fast-path tunnels, mesh paths, and resource transfers

Three read-only diagnostics cards summarize newer link-layer state:

- **Fast-path tunnels** lists authenticated QUIC sessions with session id,
  path, remote, TUN attachment/MTU, and datagrams to/from QUIC. Use
  `netctl fastpath-rendezvous begin|apply` to create/apply a direct-versus-relay
  rendezvous exchange with bounded UDP hole-punch probing.
- **Mesh paths** lists learned next-hop routes with destination, next hop,
  interface id, hop count, and expiry timestamp. Live attach remains the
  `[radio]` modem. Extra `[[network.interfaces]]` entries are currently
  registry-only and must keep `enabled = false`. Set regional modem
  parameters with `radio.region_preset` in the Network TOML draft.
- **Resource transfers** lists constrained chunked resource transfers with
  resource id, direction, state, chunks received/total, and bytes
  received/total. Start a transfer with `netctl resource-transfer --to HEX
  --data TEXT`.

Empty cards mean no sessions, routes, or transfers have been reported yet.
Use these together with the `fast-path`, `mesh`, and `resource` subsystem rows
in Service diagnostics and [networking-guide.md](networking-guide.md) /
[constrained-guide.md](constrained-guide.md) for setup and limits.

## Privacy and safe-operation checklist

- Telemetry is off by default; enabling private export or public publication
  requires an owner-scoped step-up grant and explicit expiry.
- Support bundles are redacted by default and require prepare, review,
  reviewer id, matching digest, and confirmation before files are written.
- Emergency stop preserves identity and airtime/regulatory ledgers and
  completes idempotently, including with an empty queue.
- The renderer never displays raw tokens, session chains, key material, or
  release signing keys; the Developer disclosure only shows encodings/CIDs,
  byte ranges, and effect metadata.
- Share only the reviewed output you intend to share. Never share the launch
  URL, `netd-session.json`, a browser profile containing the token, or raw
  logs with secrets. Report vulnerabilities through [SECURITY.md](../SECURITY.md).
