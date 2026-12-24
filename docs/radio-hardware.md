# LoRa radio hardware guide

This guide explains how to connect an external LoRa modem board to a
quantlinks node running the E0 constrained plane. quantlinks runs on the host
operating system; the board is a USB-serial modem, not a quantlinks compute
node. Parcel encryption, identity keys, the off-air trust ceremony, custody,
and airtime/duty-cycle policy remain on the host.

Supported board families include ESP32-S3 + SX1262 boards (Heltec LoRa32 V3
and V4) and the RAK4631 (nRF52840 + SX1262). Support is at the modem protocol
level, so any board that can run compatible firmware over USB serial can be
used.

## Supported modem protocols

quantlinks supports two external modem protocols over USB serial:

- **RNode firmware (preferred).** The host can detect the modem, read its
  firmware version, and configure frequency, bandwidth, spreading factor,
  coding rate, and TX power at startup. Use the Reticulum RNode firmware for
  RAK4631 and Heltec LoRa32 V3/V4 boards when a matching firmware target is
  available.
- **KISS TNC firmware (fallback).** Compatible KISS firmware works when an
  RNode target is unavailable. KISS has no host configuration or detect
  handshake, so set frequency, bandwidth, SF, CR, and TX power in the modem
  firmware and mirror the same values in `[radio]` so the host airtime ledger
  predicts airtime correctly.

Not supported: stock Meshtastic firmware (it does not expose RNode or KISS on
USB serial), BLE GATT connections (USB serial only), and custom quantlinks
firmware for the board.

## Flash the board

### RAK4631 with RNode firmware

1. Install Reticulum tooling (`rnodeconf` ships with Reticulum) on the host
   and connect the RAK4631 over USB.
2. Put the board into bootloader mode if `rnodeconf` requests it, then flash the
   matching RNode firmware target for RAK4631.
3. Provision and verify the device with `rnodeconf --info` (or the
   `rnodeconf` interactive menu) and confirm it detects over serial.
4. Identify the host serial device: `/dev/ttyACM0` or `/dev/ttyUSB0` on Linux,
   `/dev/cu.usbmodem*` on macOS, or `COMx` on Windows.

### Heltec LoRa32 V3 with RNode firmware

1. Connect the Heltec V3 (ESP32-S3 + SX1262) over USB.
2. Flash the matching Heltec V3 RNode firmware build using the Reticulum
   flashing workflow.
3. Verify detection and firmware identity with `rnodeconf --info`.

### Heltec LoRa32 V4

Check the current RNode firmware release for an explicit V4 target before
purchasing or flashing. If no V4 target exists in the release you are using,
use compatible KISS TNC firmware instead and mirror the modem parameters in
`[radio]`.

### Compatible KISS TNC firmware

Flash a KISS TNC build for your SX1262 board, configure the regional frequency,
bandwidth, spreading factor, coding rate, and TX power in the firmware, and
record those values for the `[radio]` section below. Keep the baud rate at the
firmware default unless you change it on both sides.

### Host permissions

- Linux: add your user to the serial device group (`dialout`, or `uucp` on
  some distributions), or run `netd` with access to the device node. Stop
  services such as ModemManager that claim ttyUSB/ttyACM devices.
- macOS: no extra driver is normally required for USB CDC devices; use the
  `/dev/cu.*` callout device.
- Windows: install the board's USB serial driver if needed and use the
  assigned `COMx` port.

## Configure quantlinks

E0 radio operation requires a signed deployment spectrum policy bundle (see
[policy.md](policy.md)). The host refuses to enable a radio without a signed
spectrum policy and rejects `[radio]` TX power or bandwidth values that exceed
the policy limits. All daemon radio transmit paths—the E0 DTN transmit pass,
the automatic mesh/messaging bridge, and resource/link frames—pass through the
signed regulatory profile and persisted airtime ledger, which enforce duty
cycle and byte budgets before a modem write.

Edit the user configuration at `<state-dir>/config.toml` (or start `netd`
with the desired document) with a constrained role and radio section, then
restart `netd` — radio changes require a daemon restart. You can select a
regional preset (`region_preset = "us915"`, `"eu868"`, `"au915"`, `"as923"`,
`"in865"`, or `"kr920"`) to supply frequency, bandwidth, SF, CR, and TX-power
defaults; any explicit field overrides the preset:

```toml
version = 1

[node]
role = "field-relay"
preset = "field"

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
frequency_hz = 915000000    # use your region's permitted band
bandwidth_khz = 125
spreading_factor = 9
coding_rate = 5
tx_power_dbm = 14
```

Create/sign a spectrum policy bundle with the offline helper (see
[policy.md](policy.md) and the [mesh network guide](mesh-network-guide.md)), then
start `netd` with the signed JSON bundle:

```sh
quantlinks-policy-sign sign --reference high-duty-cycle \
  --key issuer.key --out spectrum-policy.json
netd --role field-relay --state-dir "$STATE" --policy-bundle spectrum-policy.json
```

For KISS firmware, set `kind = "kiss"` and ensure `frequency_hz`,
`bandwidth_khz`, `spreading_factor`, `coding_rate`, and `tx_power_dbm` match
what you configured in the modem firmware.

## Verify the connection

```sh
netctl radio status
netctl diagnostics
netctl doctor
```

`netctl radio status` reports the `radio` diagnostics subsystem (`ok` when
attached, `degraded` when configured but not attached) plus counters for TX/RX
frames, write errors, queued inbound frames, and dropped frames. On RNode the
detail line includes the hexadecimal firmware bytes reported by detect. With
`kind = "rnode"`, the daemon opens the port and runs the detect/configuration
handshake automatically; with `kind = "kiss"` it opens the port and begins
framing data.

The hardware serial path is compiled into release packages. Source builds need
the `hardware` feature, for example:

```sh
cargo build -p quantlinks-node-daemon --features quantlinks-node-daemon/hardware
```

Without the feature the daemon still starts and reports the radio as failed
with an explicit hardware-unavailable error.

For a complete multi-node setup with a relay node, discovery checks, and a
relayed message test, see the [mesh network guide](mesh-network-guide.md).

## End-to-end smoke test

1. Flash RNode or KISS firmware and verify the board detects on the host.
2. Configure `[radio]` and a signed spectrum policy bundle, then restart `netd`.
3. Run `netctl radio status` and confirm `status: ok` and an attached state.
4. Install a signed contact plan on both nodes so a contact window is open.
5. Queue a parcel and run the E0 transmit pass; check `netctl radio status` TX
   counters increase and custody entries drain only after the modem write
   succeeds.
6. Send a parcel from the peer and confirm the inbound frame is decoded into
   durable custody (`dtn_entries` increases and delivery returns the payload).

## Troubleshooting

| Symptom | Checks |
| --- | --- |
| `radio: failed`, `serial device not found` | Verify the device path, cable, and board power; replug and confirm `/dev/cu.*` or `/dev/ttyACM*`/`COMx`. |
| `serial port permission denied` | Add the user to `dialout`/`uucp`, fix device ACLs, or restart the service with access. |
| `serial device open failed` (busy) | Close serial monitors/browsers and stop ModemManager or other services holding the port. |
| `RNode detect timed out` | Confirm RNode firmware is flashed and the baud rate matches; run `rnodeconf --info` while `netd` is stopped. |
| `RNode reported error during configuration` | Check frequency/bandwidth/SF/CR/TX power are supported by the board and region; check `rnode_last_error` in diagnostics. |
| KISS board transmits nothing | Confirm the firmware is a KISS TNC build, baud matches, and the `[radio]` parameters mirror the firmware settings. |
| `radio enable requires signed spectrum policy` / `RegulatoryRefused` | Supply `--policy-bundle`, ensure duty cycle is non-zero, and keep TX power/bandwidth within the signed policy. |
| `air-interface hardware feature not enabled` | Rebuild with `--features quantlinks-node-daemon/hardware` or use a release package. |
| Parcels remain in custody after transmit | Radio write failed or contact window/ledger refused the frame; inspect `netctl radio status`, `netctl logs`, and the signed contact plan. |

## Limitations and security notes

- RNode and KISS firmware provide no end-to-end delivery acknowledgement; a
  successful modem write means the frame was handed to the radio, and E0
  custody receipts remain the end-to-end confirmation mechanism.
- The USB serial link is a local trust boundary: anyone with access to the
  host port can inject or observe modem frames. Parcel payloads remain
  protected by the E0 ratchet and AES-256-GCM, and air operation requires the
  off-air ceremony described in the [constrained guide](constrained-guide.md).
- BLE transport, Meshtastic protocol support, and flashing from the desktop UI
  are not included.
- Live interactive media and TUN/plugin workloads remain rejected at E0.
- This is alpha software without an independent security review; validate
  behavior on your board before relying on it.
