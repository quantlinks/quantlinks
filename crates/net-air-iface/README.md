# quantlinks-net-air-iface

Deterministic air-interface drivers and framing/escaping for RNode, KISS,
AX.25, serial, BLE, and Pipe. The crate forbids unsafe code and uses no ambient
I/O; hardware-dependent probes are ignored unless hardware is present.

## Framing codecs

- `KissFramer`: FEND/FESC/TFEND/TFESC escaping with strict delimiter/escape
  validation.
- `HdlcFramer` / `SerialFramer`: HDLC flag/escape framing with CRC-16/CCITT
  verification.
- `RNodeFramer`: RNode command + payload over HDLC framing.
- `Ax25Address` / `Ax25Frame`: callsign/SSID addressing, UI control/PID, and
  AX.25 FCS verification.
- `BleFramer`: 2-byte little-endian length-prefixed BLE GATT frames.
- `PipeFramer`: 4-byte big-endian length-prefixed deterministic Pipe frames.

## Drivers and hot-plug

- `InterfaceDriver` defines open/close/send/recv/fail/poll-events/last-wire
  operations; `RNodeDriver`, `KissDriver`, `Ax25Driver`, `SerialDriver`,
  `BleDriver` support deterministic loopback mode, and `PipeDriver::pair`
  provides a connected deterministic mock pair.
- `HotplugTracker` records attach/detach/failure events with virtual timestamps.
- `hardware` is an optional Cargo feature backed by `serial2` for live
  TTY/com-port transport. `HardwareSerialDriver` applies RNode, KISS, serial,
  AX.25-over-KISS, and BLE length-prefix framing over a real serial port and
  returns explicit hardware-unavailable errors when disabled. `BleGattFramer`
  fragments/reassembles BLE frames against a negotiated ATT MTU. The crate keeps
  `#![forbid(unsafe_code)]`; hardware-dependent tests are `#[ignore]` unless
  hardware is present, while PTY-pair tests run deterministically.

## Tests

- `tests/phase11_iface.rs`: framing roundtrips/escaping/CRC rejection for every
  interface path, loopback/mock driver lifecycle tests, Pipe pair transport,
  hot-plug/failure reporting, and an ignored hardware-dependent probe.
