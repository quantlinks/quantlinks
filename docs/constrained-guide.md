# Constrained and delay-tolerant operation

The E0 constrained plane runs from 5 bps to 10 kbps over parcel,
store-and-forward, and radio paths. This guide covers parcel framing, off-air
trust setup, radio interfaces, airtime/regulatory control, custody, delay-
tolerant contact plans, and resilience modes.

## E0 framing and addressing

- Maximum E0 MTU is 255 bytes. Parcel framing adds a 6-byte metadata header,
  2-byte ratchet counter, and fixed 16-byte AES-256-GCM tag (24-byte overhead);
  unstable links may use a 6-byte SCHC-style compressed header. There is no
  truncated-tag mode. Long identity keys/DIDs never appear in over-the-air
  addresses.
- Addresses use an 8-byte global handle, 4-byte DAG node id, and 2-byte service
  id. Handle bindings are verified and rotates through signed `HandleRotation`
  records at ceremony/E1+.
- Off-air ceremony: ML-KEM-1024 plus PSK exchange with ML-DSA-87 identity
  document import/export. The air path uses only the symmetric HKDF-SHA384
  ratchet and AES-256-GCM per parcel, with per-parcel forward-secret advance
  and explicit rekey interval (default 1,024 parcels, max 65,535). Tests assert
  no asymmetric operation is referenced by air modules.
- Parcel envelopes carry message id, source/destination handles, expiry,
  priority, custody flag, and sequence. Per-source sliding sequence window is
  128 entries with message-id deduplication and persisted `SequenceVector`
  synchronization (no Bloom filters).
- E0 fountain-profile symbols (non-RFC-6330) use 4-byte ids and 128–256 byte
  payloads with deterministic GF(256) Cauchy MDS decoding and final SHA-384
  object-hash verification. The legacy API name `E0RaptorQObject` is retained;
  it does not claim RFC 6330 compatibility.

## Radio interfaces and hardware

For end-to-end external modem setup (flashing RNode or KISS firmware on
Heltec LoRa32 V3/V4, RAK4631, or other SX1262 boards, host permissions, the
`[radio]` config section, and verification), see the
[LoRa radio hardware guide](radio-hardware.md) and the
[mesh network guide](mesh-network-guide.md) for multi-node setup. In short: run quantlinks on the
host, attach the board over USB serial as an RNode or KISS modem, and configure
`[radio]` with a signed spectrum policy bundle. Radio configuration changes
require a `netd` restart; check attachment with `netctl radio status`.

`net-air-iface` supports RNode, KISS, AX.25, serial, BLE, and Pipe transports
with deterministic mock/loopback drivers:

- KISS FEND/FESC/TFEND/TFESC escaping; HDLC flag/escape framing with
  CRC-16/CCITT; RNode command framing; AX.25 addressing/UI/PID/FCS; 2-byte
  little-endian BLE frames; 4-byte big-endian length-prefixed Pipe frames.
- `InterfaceDriver` defines open/close/send/recv/fail/poll/last-wire; hotplug
  tracker records attach/detach/failure events. `PipeDriver::pair` provides a
  deterministic connected pair.
- Live serial hardware requires the optional `hardware` Cargo feature
  (`serial2`); otherwise hardware operations return explicit
  hardware-unavailable errors. Hardware-dependent tests are ignored unless
  hardware/PTY is present. The crate forbids `unsafe` code.

## Discovery, DODAG, and airtime regulation

- DODAG/Trickle topology uses ETX × airtime metrics, Trickle suppression,
  local DIO broadcasts, and PoW-gated on-demand path requests with cached
  responses (max PoW attempts 1,000,000; default path cache TTL 300,000 ms).
  `ensure_constrained_discovery` rejects flat flooding and DHT below E2.
- `net-air` tracks per-node/interface/channel airtime in a rolling window
  (default 3,600,000 ms) and predicts transmissions before commit. Refusals:
  band not allowed, channel width exceeded, TX power exceeded, LBT required,
  dwell time exceeded, duty cycle exceeded, TX budget exceeded, frame too
  large. Ledger snapshots preserve regulatory audit history; emergency stop
  clears the transmit queue while preserving the ledger.
- CSMA/LBT provides deterministic listen-before-talk evaluation and
  exponential backoff; fragmentation supports up to 1,024 fragments and 1 MiB
  reassembled payload with an FEC hook.
- Regulatory profiles are derived only from signed deployment `PolicyBundle`
  spectrum fields (`allowed_bands`, `max_tx_power_dbm`,
  `max_duty_cycle_permille`, `max_dwell_time_ms`, `lbt_required`,
  `max_channel_width_khz`); there are no hardcoded country tables. E0,
  field-relay, Field preset, or constrained-parcel routing requires a signed
  spectrum policy; zero allowed duty cycle is refused. Supply it via
  `netd --policy-bundle PATH` or a role binary; see
  [programs.md](programs.md) and [policy.md](policy.md).

## Custody and sneakernet

- Durable E0 custody storage (`net-parcel`) persists custody records with
  TTL/priority scheduling, quota accounting, GC, per-source sequence vectors,
  and sneakernet bundles (stored keyed by 16-byte bundle id) in crash-safe
  single-transaction redb writes.
- `CustodyQueue` supports quota/rate-limited enqueue, TTL/priority ordering,
  sleeping-leaf store-and-forward drain, and signed/encrypted
  `SneakernetBundle` export/import with preserved message id/expiry.
- The daemon `dtn-custody` workload runs only on roles with `ParcelE0` surface
  (desktop, appliance, headless-relay, field-relay; not CI). Store-and-forward
  is configured in `[store_forward]`: `location` defines where custody,
  contact-plan, ledger, and sneakernet data live (`null` →
  `<state-dir>/workloads/dtn`; relative paths resolve under `<state-dir>`),
  `max_bytes`/`max_entries` cap space and queued messages,
  `message_expiry_secs` sets the default message TTL, and
  `max_sneakernet_bundles`/`max_sneakernet_bytes` cap removable-media bundles.
  Location/quota/expiry changes apply live and migrate queued custody when the
  location changes. Inspect the `store-forward` diagnostics subsystem, the
  `daemon_store_forward_*` metrics, or `netctl resilience explain --json`.

## Cross-envelope communication

- `net-dtn::cross_envelope` provides one unified message model and automatic
  path adaptation: measured paths below 10 kbps select E0 store-and-forward
  parcels, while 10 kbps–10 Gbps paths select E1–E3 direct streams. No manual
  envelope choice is required per conversation.
- E0 messages fragment to the 255-byte E0 frame budget (231-byte parcel payload
  budget; 37-byte cross-envelope header; 194-byte body chunks) and reassemble
  with bounded partial-message/byte quotas, expiry cleanup, and message-id
  verification. E1–E3 messages use canonical direct-stream bundle frames.
- `CrossEnvelopeNetwork` routes hop-by-hop across scheduled contact windows:
  a 5 kbps lunar endpoint can exchange messages with a 10 Gbps desktop through
  an E0-to-E3 relay, two 5 kbps constrained endpoints can message each other
  directly or through a relay, and the desktop can reply in reverse. Closed
  contact windows exercise store-and-forward queueing; messages that expire
  before the window opens fail closed, and configured byte/message quotas reject
  oversized custody payloads.
- The live daemon exposes `SendMessage`, `ListMessages`, `TransmitMessages`,
  and `IngestMessageFrames` over the versioned API, local IPC, loopback web
  bridge, and Tauri bridge. A node's local identity is `node.display_name` (or
  the role name), and constrained mode is selected automatically for
  field-relay/E0-only roles, `field`/`deep-space` presets, or measured link
  rates below 10 kbps. `SendMessage` queues E0 fragments in the configured
  durable store-and-forward location or a direct E3 frame; `TransmitMessages`
  emits canonical parcel/direct frames for radio or transport delivery; and
  `IngestMessageFrames` reassembles parcels, delivers local messages to the
  inbox, and forwards relays across E0↔E3 boundaries using learned peer
  envelopes. The desktop Messages surface provides the composer/inbox UI, and
  `netctl send-message`/`messages`/`mark-messages-read` (plus `transmit-messages` and
  `ingest-message-frames` for radio/transport bridge processes) provide the
  constrained-side CLI path.
- Automatic live exchange is enabled with `[messaging]`: `udp_bind` starts a
  background UDP frame worker that drains queued frames to `udp_peers` and
  automatically ingests/decodes inbound datagrams through the same reassembly
  and relay path; `bridge_radio = true` similarly bridges E0 frames through an
  enabled RNode/KISS `[radio]` modem and ingests received wire frames. No
  external frame mover is required: Moon/E0 and desktop/E3 peers exchange
  messages automatically once both endpoints list each other under
  `messaging.udp_peers` with matching `messaging.udp_peer_ids` endpoint IDs
  (peer frames are authenticated and sealed through mesh link sessions), or
  communicate over the radio pair; relay nodes with
  `routing.allow_relay = true` automatically convert E0↔E3 frames.

## Delay-tolerant networking (contact plans)

- `ContactPlan` is versioned and ML-DSA-87 signed by its issuer with
  `PlanProvenance` (source, authority, import TAI). Contacts carry peer DID,
  start/end TAI, uplink/downlink rates, delay, jitter, cost, reliability, and
  guard time. Validation covers signature, version, provenance, and contact
  reconciliation tolerances.
- Time is TAI-based (`TaiTime`, `UtcTime`, `MissionClock`) with injected TAI-UTC
  offsets and mission-time conversion. DSN/LunaNet JSON schedule import is
  supported (`import_dsn_lunanet_contacts`/`import_dsn_lunanet_plan`).
- Bundles carry id, source/destination DIDs, creation/expiry, priority, custody
  flag, sequence, and bounded payload (≤64 KiB). `CustodyLedger` records
  receipts and rejects expired bundles or missing custody flags. Routing uses
  earliest feasible guarded contact before expiry.
- Deep-space reference profile (`moon_reference`): 2.56 s RTT, 1–10 Mbps down,
  256 kbps–1 Mbps up, 8–12 contact hours/day, 14-day blackout, 1e-3 BER.
  Virtual-time simulation covers blackout clipping, BER corruption,
  lease/authority checks, expiry, and delivery/non-expiry semantics.
- Partition authority combines leases with clock-skew confidence, offline
  revocation epoch bundles, and a large replay window; lease/revocation checks
  fail closed.

## Resilience modes and link adaptation

- `LinkAdapter` adapts spreading factor, bandwidth, coding rate, frame size, and
  TX power from SNR/BER observations within policy bounds.
- FEC policy chooses LDPC for moderate links and fountain/erasure coding for
  high-loss/large payloads; `ResilienceFecHook` provides bounded parity bytes.
  Erasure symbols use the E0 fountain-profile codec, and
  `simulate_contact_erasure` models completion across failed contacts.
- Contact-aware and deep-space modes use NACK-only ARQ with retransmit limits
  and explicitly disable keepalive/RTT-bound timers. `MakeBeforeBreakQueue`
  prepares a new path, queues frames in order, and drains them on switch.
- `ResilienceModePolicy` reports FEC preference, ARQ mode, control-frame
  duplication, and reordering window. Delivery estimates are available before
  bulk fetches; UI Resilience shows mode, contact window, airtime, and ETAs.

## Hardware caveats

Deterministic virtual-time simulations cover protocol behavior; real radio
energy-per-delivered-byte and ML-DSA-87 timing variance require target hardware
measurement. Hardware-dependent integration tests skip cleanly when hardware
is absent. Optional author-run harness metadata lives under
`docs/measurements/`; it is not a universal SLA. See
[verification.md](verification.md), [limits.md](limits.md), and
[threat-model.md](threat-model.md).
