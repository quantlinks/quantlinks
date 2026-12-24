# Mesh network setup with RNode and KISS modems

This guide builds a small shared-channel LoRa mesh: two or three host machines,
each running `netd` with one USB-serial RNode or KISS modem, discovering each
other automatically and relaying encrypted messages through a middle node. It
assumes you have read [radio-hardware.md](radio-hardware.md) for board flashing
and host serial permissions.

## Topology and modem choice

- **RNode firmware (preferred):** the host detects the modem and configures
  frequency, bandwidth, spreading factor, coding rate, and TX power at startup.
- **KISS TNC firmware (fallback):** the host cannot detect or configure the
  modem. Set the radio parameters in the firmware and mirror the exact same
  values in `[radio]` on every node so the airtime ledger predicts airtime.
- All nodes must use the **same frequency, bandwidth, spreading factor, coding
  rate, and sync/channel** (for KISS firmware) and be within radio range of the
  relay node. One shared RF channel gives store-and-forward relay without a
  second modem.

A three-node chain looks like:

```text
node A (desktop / end node)  <-- RF -->  node B (relay)  <-- RF -->  node C (end node)
```

Node B has `routing.allow_relay = true`. Nodes A and C do not need static peer
entries or a contact plan for a connected mesh: scoped announces populate the
path table and discovered peers automatically start link setup. Contact plans
remain for scheduled or disconnected DTN links.

> **Current hardware boundary:** the live USB-serial modem path is `[radio]`;
> one modem per node is attached by the daemon. `[[network.interfaces]]`
> entries declare additional scoped interfaces for the mesh registry but do
> not open a second USB-serial modem. Two-channel bridging with two boards on
> one host is not implemented. Bluetooth/BLE and Meshtastic firmware are not
> supported.

## 1. Prerequisites on every node

1. Flash RNode or KISS firmware and verify the board appears on the host:
   - Linux: `/dev/ttyACM0` or `/dev/ttyUSB0`, user in `dialout`/`uucp`, stop
     ModemManager or anything holding the port.
   - macOS: `/dev/cu.usbmodem*`.
   - Windows: `COMx` with the board's USB serial driver.
2. Install a release package (hardware serial is compiled in) or build from
   source with the hardware feature:

```sh
cargo build -p quantlinks-node-daemon --features quantlinks-node-daemon/hardware
```

3. Attach the antenna before transmitting. Confirm your regional band and
   duty-cycle limits and keep TX power/bandwidth within the signed spectrum
   policy.

## 2. Sign a spectrum policy

E0 radio operation requires a signed spectrum `PolicyBundle`. Use the offline
signing helper on an issuer machine (keep the seed file offline; see
[policy.md](policy.md)):

```sh
quantlinks-policy-sign keygen --out issuer.key
chmod 600 issuer.key
quantlinks-policy-sign sign --reference high-duty-cycle \
  --key issuer.key --out spectrum-policy.json
quantlinks-policy-sign verify --input spectrum-policy.json
```

For real deployments, start from a custom JSON policy with your allowed bands,
duty cycle, dwell time, TX power, LBT requirement, and channel width; the
reference bundle is a template, not a regulatory determination. Supply the
signed file as `--policy-bundle spectrum-policy.json` to `netd`. All nodes must
trust the same policy layer(s); child layers may only restrict parent layers.

`policy_fixture` in `crates/netctl/examples` is a deterministic test helper,
not for production keys.

## 3. Per-node configuration

Create `config.toml` under each node's state directory. The examples below use
the Field preset and constrained-parcel routing, and match the common
`us915` regional preset; substitute your region (`eu868`, `au915`, `as923`,
`in865`, or `kr920`) or explicit values. The regional preset supplies defaults
for unset radio fields; explicit fields override them.

### Node A — end node

```toml
version = 1

[node]
role = "desktop"
preset = "field"
display_name = "node-a"

[network]
allowed_routing_profiles = ["constrained-parcel"]

[routing]
default_profile = "constrained-parcel"

[radio]
enabled = true
kind = "rnode"              # or "kiss"
device = "/dev/ttyACM0"     # macOS: /dev/cu.usbmodem1101, Windows: COM5
baud = 115200
mtu = 255
region_preset = "us915"

[messaging]
bridge_radio = true
```

### Node B — relay

Copy Node A's config and change:

```toml
[node]
role = "desktop"
preset = "field"
display_name = "node-b"

[routing]
default_profile = "constrained-parcel"
allow_relay = true
```

### Node C — end node

Copy Node A's config with `display_name = "node-c"`, its own radio device path,
and the same radio parameters.

For KISS firmware, set `kind = "kiss"` and either use the same `region_preset`
or mirror the firmware's explicit `frequency_hz`, `bandwidth_khz`,
`spreading_factor`, `coding_rate`, and `tx_power_dbm` in `[radio]`. The host
uses those values for airtime prediction; it does not send configuration
commands to a KISS TNC.

For headless field nodes, replace the role with `field-relay` and use `netctl`
instead of the web UI (field-relay does not expose the web admin surface).

## 4. Start the nodes

Start each node with the signed policy bundle; restart after any `[radio]`
change:

```sh
netd --role desktop --state-dir /var/lib/quantlinks/node-a \
  --policy-bundle spectrum-policy.json
# optional web admin for the UI steps:
netd --role desktop --state-dir /var/lib/quantlinks/node-a \
  --policy-bundle spectrum-policy.json --web --web-port 9443
```

Repeat on B and C with their state directories. Use separate machines (or
separate state directories and serial devices where supported).

## 5. Verify attachment, discovery, and paths

On each node:

```sh
netctl --state-dir "$STATE" --role desktop radio status
netctl --state-dir "$STATE" --role desktop diagnostics --json
```

`radio status` reports `status: ok` and an attached state, with TX/RX frames
and `daemon_radio_*` metrics when the modem is open. In the web UI, open
**Diagnostics** and check:

- **Service diagnostics** subsystem rows for `radio`, `frame-transport`, and
  `mesh`.
- **External radio modem** for the configured radio keys and attachment detail.
- **Mesh paths** for learned next-hop routes (destination, next hop, interface,
  hops, expiry).

![External radio modem diagnostics](assets/screenshots/diagnostics-radio.png "External radio modem")

![Learned mesh paths](assets/screenshots/diagnostics-mesh.png "Mesh paths")

Peers are discovered through scoped announces; direct inbound frames teach the
messaging runtime the peer's envelope. Wait for announce/link exchanges before
sending; if no paths appear, see Troubleshooting below.

## 6. Exchange messages and test relaying

From node A's UI **Connect → Messages**, or with `netctl` on A:

```sh
netctl --state-dir "$STATE_A" --role desktop send-message \
  --to node-c --body "hello from A via B" --expires-in 3600
netctl --state-dir "$STATE_A" --role desktop messages --json
```

Check every node:

- Node C shows the delivered message in its inbox.
- Node B shows the message as relayed (if its record retention includes relay
  traffic) and cannot read the application payload at the link/parcel layer.
- Node A/B/C `netctl status` keeps `duty_cycle_compliant: true` and airtime
  utilization within policy.

To exercise store-and-forward, power down C, send from A, then power C back on
and confirm the queued message drains when a path appears. See
[constrained-guide.md](constrained-guide.md#cross-envelope-communication) for
expiry/quota behavior.

## 7. KISS-specific checklist

- Firmware is a KISS TNC build (not stock Meshtastic), with matching baud rate
  on host and board.
- Frequency, bandwidth, spreading factor, coding rate, TX power, and any
  channel/sync setting match on every node.
- `[radio]` parameters mirror the firmware; mismatch makes airtime predictions
  wrong and can prevent peers from decoding each other.
- KISS has no detect/configure handshake: attachment can succeed without any
  firmware identity report.

## Troubleshooting

| Symptom | Checks |
| --- | --- |
| `radio: failed`, `serial device not found` | Device path, cable, power; replug; confirm `/dev/cu.*`, `/dev/ttyACM*`, or `COMx`. |
| `serial port permission denied` or busy | Add user to `dialout`/`uucp`, fix ACLs, close serial monitors, stop ModemManager. |
| `RNode detect timed out` | Confirm RNode firmware and baud; run `rnodeconf --info` while `netd` is stopped. |
| No mesh paths or peers | Same frequency/bandwidth/SF/CR and channel; antennas/range; Field preset or constrained-parcel routing enabled; nodes running long enough to exchange announces; `routing.allow_relay = true` on relay B. |
| KISS board transmits nothing | KISS TNC firmware, baud match, and `[radio]` parameter mirroring. |
| `radio enable requires signed spectrum policy` / `RegulatoryRefused` | Pass `--policy-bundle`, ensure non-zero duty cycle, and keep TX power/bandwidth within policy. |
| `air-interface hardware feature not enabled` | Use a release package or rebuild with `--features quantlinks-node-daemon/hardware`. |
| Messages queued but not draining | Check `bridge_radio = true`, `frame-transport` diagnostics, enabled radio, and restart after config changes. |
| Relay not forwarding | Set `routing.allow_relay = true` on B and confirm it is in range of both ends. |
| Parcels stay in custody | Radio write failed or contact window/airtime ledger refused the frame; inspect `radio status`, `logs`, and signed contact plan. |

## Limits and security notes

- RNode/KISS provide no end-to-end delivery acknowledgement; a successful
  modem write only means the frame was handed to the radio. E0 custody receipts
  are the end-to-end confirmation.
- The USB serial link is a local trust boundary. Parcel payloads remain
  protected by the E0 ratchet and AES-256-GCM; air operation requires the
  off-air ceremony/trust setup described in
  [constrained-guide.md](constrained-guide.md).
- One live `[radio]` modem per node and shared-channel topology only; no BLE,
  Meshtastic, two-channel bridge, or flashing from the UI.
- Live interactive media and TUN/plugin workloads remain rejected at E0.
- This is alpha software without an independent security review; validate
  behavior on your boards and against local regulations before relying on it.
