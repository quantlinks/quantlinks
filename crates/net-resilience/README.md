# quantlinks-net-resilience

Sans-io link adaptation, FEC/erasure preferences, NACK-only ARQ,
make-before-break path queueing, and resilience mode policies for quantlinks.

## Link adaptation and FEC

- `LinkObservation` supplies SNR (tenths dB) and BER (ppm) inputs;
  `LinkAdapter` deterministically adapts spreading factor, bandwidth, coding
  rate, frame size, and TX power with `TxPowerPolicyHook` and `LinkPolicy`
  bounds.
- `FecPolicy` prefers LDPC for moderate links and RaptorQ for high-loss/large
  payloads with parity-ratio decisions. `ResilienceFecHook` implements
  `net-air`'s `FecHook` with XOR parity bytes.
- `NackOnlyArq` builds NACK gap ranges and enforces retransmit limits; contact
  and deep-space mode policies use NACK-only ARQ, never retransmit-first.

## Erasure coding and path changes

- `encode_erasure_symbols`, `decode_erasure_symbols`, and
  `simulate_contact_erasure` use the E0 fountain-profile (non-RFC-6330) fountain codec from
  `net-constrained` to complete transfers across simulated failed contacts.
- `MakeBeforeBreakQueue` prepares a new path, queues frames before teardown,
  and drains them in order on switch.

## Modes and reporting

`ResilienceMode` selects best effort, contact aware, or deep space from path
characteristics; `ResilienceModePolicy` reports FEC preference, NACK-only ARQ,
control-frame duplication, reordering window, and explicitly disables
keepalive/RTT-bound timers in contact-aware and deep-space modes.
`select_and_report` combines mode, link adaptation, and FEC selection.

## Tests

- `tests/phase12_resilience.rs`: link adaptation/power hooks, FEC hook
  integration with `net-air` fragmentation, NACK-only ARQ, erasure transfer
  across failed contacts, make-before-break queueing, mode selection/reporting,
  and a property loop asserting no keepalive/RTT-bound timers in contact modes.
