# 0028 — External LoRa radio modems: RNode preferred, KISS fallback

- **Status:** accepted
- **Date:** 2026-12-20
- **Deciders:** maintainers / owner

## Context

quantlinks targets constrained E0 operation over LoRa, but boards such as
Heltec LoRa32 V3/V4 (ESP32-S3 + SX1262) and RAK4631 (nRF52840 + SX1262) run
microcontroller firmware and cannot host the Rust daemon. The existing
`net-air-iface` drivers were library/test primitives; `node-daemon` had no
radio attachment path, no radio config, and `transmit_due` never wrote frames
to a device.

## Decision

Treat the board as an external USB-serial modem and do not ship custom
quantlinks board firmware. Support two host-visible protocols:

1. **RNode firmware (preferred):** host performs detect and radio parameter
   configuration using the RNode serial command set over HDLC framing.
2. **KISS TNC firmware (fallback):** host opens the serial port with KISS
   framing; modem parameters are configured in firmware and mirrored in the
   host `[radio]` config for airtime prediction.

Add a `[radio]` config section, a dedicated `node-daemon` radio worker thread
with bounded queues/reconnect/status, live frame TX/RX integration into the E0
custody/ledger path, `netctl radio status` backed by diagnostics, and a
hardware guide covering flashing, configuration, and verification. Release
packages build `node-daemon` with the `hardware` feature. Radio config changes
require a daemon restart.

## Consequences

### Positive

- Users can attach common SX1262 boards with existing RNode or KISS firmware.
- Airtime/duty-cycle policy remains enforced on the host before any write.
- Failed writes leave parcels in custody instead of silently acknowledging.
- Status, counters, and firmware identity are visible through existing
  diagnostics without new management RPCs.

### Negative / costs

- USB serial only; no BLE GATT or Meshtastic stock firmware support.
- RNode/KISS have no delivery acknowledgement; custody receipts stay
  end-to-end.
- Radio config is read at daemon startup and cannot be hot-applied.
- Hardware validation remains author-run and board/firmware dependent; Heltec
  V4 requires a matching RNode firmware target or KISS fallback.

### Follow-ups

- Add a dedicated `GetRadioStatus` API/UI panel if radio usage grows beyond
  diagnostics.
- Record real-board validation evidence for RAK4631 and Heltec V3/V4.

## Alternatives considered

- **Custom quantlinks board firmware:** duplicates RNode/KISS stacks and
  creates a second firmware maintenance surface.
- **Meshtastic protocol support:** Meshtastic does not expose RNode/KISS on USB
  serial and carries its own routing/encryption stack.
- **BLE transport first:** adds platform-specific GATT complexity before the
  serial path is validated on hardware.
