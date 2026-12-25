# Two-node walkthrough

This walkthrough gives you a quick, self-contained way to see quantlinks move a
message between two local nodes without any network setup, accounts, or external
services. It is intended as a first hands-on check after the
[quick start](quickstart.md).

For background on the app controls, see the [app guide](app-guide.md); for the
underlying transport and envelope settings, see the
[configuration guide](configuration-guide.md) and [networking guide](networking-guide.md).

## One-command demo

Install a release package or build a production artifact with the platform
packaging scripts first (see [quickstart.md](quickstart.md)), then run the demo
script:

```sh
./scripts/demo/two-node-message.sh
```

The script uses installed `netd`/`netctl` commands from `PATH` or staged
release binaries when present. You can also point it at a specific pair with
`NETD_BIN` and `NETCTL_BIN` (for example from an unpacked release tarball).
It creates two isolated temporary state directories, starts two
`netd --role desktop` processes, sends a message from `alpha` to `beta`, hands
the resulting transport frame to `beta`, prints the delivered message, and
cleans up both processes and temporary files.

## What happens under the hood

Each node has its own state directory and display name. The demo is equivalent
to the following steps (using the source-checkout binaries directly).

### 1. Create two state directories

```sh
WORK="$(mktemp -d)"
mkdir -p "$WORK/alpha" "$WORK/beta"
printf '[node]\ndisplay_name = "alpha"\n' > "$WORK/alpha/config.toml"
printf '[node]\ndisplay_name = "beta"\n' > "$WORK/beta/config.toml"
```

### 2. Start both desktop-role nodes

Each node writes a user-private session file (`netd-session.json`) into its
state directory:

```sh
netd --role desktop --state-dir "$WORK/alpha" &
netd --role desktop --state-dir "$WORK/beta" &
```

If you are using an unpacked archive, replace `netd` and `netctl` with the
`bin/` paths from that archive (for example `/opt/quantlinks/bin/netd`).

### 3. Queue a message on alpha and turn it into transport frames

```sh
netctl --state-dir "$WORK/alpha" --role desktop \
  send-message --to beta --body "hello from alpha" --expires-in 3600 --json
netctl --state-dir "$WORK/alpha" --role desktop \
  transmit-messages --max-frames 64 --json > "$WORK/transmit.json"
```

### 4. Deliver the frame to beta and inspect its inbox

```sh
netctl --state-dir "$WORK/beta" --role desktop \
  ingest-message-frames --frames-json "$(python3 -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1]))["frames"]))' "$WORK/transmit.json")" --json
netctl --state-dir "$WORK/beta" --role desktop messages --json
```

### 5. Stop the nodes and remove the temporary directory

End the two background `netd` processes and remove `$WORK` when you are done.

The message uses the E3 direct-stream envelope in the desktop role. The
`transmit-messages` and `ingest-message-frames` steps make the frame handoff
explicit so the walkthrough works offline and without extra interface
configuration. In normal use, the daemon's transport worker exchanges frames
automatically when transport is configured.

## Try it in the control plane

Start either node with loopback web administration enabled:

```sh
netd --role desktop --state-dir "$WORK/beta" \
  --web --web-port 9444
```

Open the authenticated local URL as described in
[Start a local node](quickstart.md#2-start-a-local-node), then open **Connect**
to see the Messages card and the inbound message history. The session file is
private to your user and its bearer token is a secret; use the
[web-admin URL lookup](quickstart.md#3-open-and-explore-the-control-plane)
helper in the quick start rather than sharing or copying the file.

## Enable automatic exchange between peers

To let two long-running nodes exchange messages automatically over loopback UDP,
configure `[messaging]` in each node's `config.toml` with matching `udp_bind`,
`udp_peers`, and `udp_peer_ids` values, then restart `netd`. The
[app guide](app-guide.md#send-and-read-messages) shows the configuration keys
and message workflow. For constrained or field deployments, see the
[constrained guide](constrained-guide.md) and
[radio hardware guide](radio-hardware.md).

## Next steps

- [Quick start](quickstart.md) — install, run, and verify a local node
- [Using the app](app-guide.md) — walk through every control-plane workflow
- [CLI reference](cli-reference.md) — commands, flags, and exit codes
- [Troubleshooting](troubleshooting.md) — diagnostics and common failures
