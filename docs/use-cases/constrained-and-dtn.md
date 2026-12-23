# Constrained and delay-tolerant links

The E0 constrained plane spans 5 bps–10 kbps over parcels, store-and-forward
custody, and radio links; broadband paths use E1–E3. One identity, capability,
and message model spans both, and the system selects the envelope per path
instead of requiring a per-conversation choice.

![Resilience surface with contact window and store-and-forward](../assets/screenshots/resilience.png "Resilience and store-and-forward")

## Bring up a constrained node

1. Flash an RNode or compatible KISS modem as described in
   [radio-hardware.md](../radio-hardware.md). The board is a USB-serial modem;
   parcel crypto, identity, custody, and airtime policy stay on the host.
2. Create/sign a spectrum policy with `quantlinks-policy-sign` (see
   [policy.md](../policy.md)) and pass it to the daemon:
   `netd --role field-relay --state-dir "$STATE" --policy-bundle spectrum-policy.json`.
3. Configure the Field or Deep-space preset and constrained-parcel routing, plus
   `[radio]` parameters matching the board firmware (KISS requires mirroring
   frequency, bandwidth, SF, CR, and TX power in both places).
4. Start a node, inspect `netctl radio status`, **External radio modem** and
   **Mesh paths** on Diagnostics, and **Resilience** for contact-window,
   airtime, and store-and-forward state.

For a complete multi-node setup see the
[mesh network guide](../mesh-network-guide.md).

## Messages, custody, and sneakernet

```sh
netctl --state-dir "$STATE" --role field-relay send-message \
  --to <destination> --body "hello over E0" --expires-in 3600 --json
netctl --state-dir "$STATE" --role field-relay messages --json
netctl --state-dir "$STATE" --role field-relay radio status --json
```

- Durable custody (`net-parcel`) persists TTL/priority-ordered records, quotas,
  sequence vectors, and sneakernet bundles in crash-safe redb writes.
- `[store_forward]` controls location, byte/entry quotas, message expiry, and
  removable-media bundle caps.
- Signed contact plans (DSN/LunaNet import) schedule disconnected links; deep-
  space reference profile covers 2.56 s RTT, 14-day blackout, and 1e-3 BER in
  virtual-time simulations.
- Every radio transmission passes the signed regulatory profile, persisted
  airtime ledger, LBT/backoff, and per-neighbour priority queues.

## 5 bps to 10 Gbps and HF/optical boundaries

- Envelope table and hard cutoffs are in
  [networking-guide.md](../networking-guide.md#envelopes-and-hard-cutoffs).
  QUIC on E0 is rejected; E0 accepts store-and-forward messages and small
  resumable resources.
- HF and optical links use the constrained plane and interface drivers
  (KISS/AX.25 over serial, serial/Pipe framing). There is no turnkey
  HF-radio/optical-modem hardware guide equivalent to the LoRa RNode guide;
  these paths are exercised through drivers and deterministic harnesses.
- Delay-tolerant contact plans, custody receipts, and sneakernet are the
  mechanisms for links where no continuous path exists.

See [constrained-guide.md](../constrained-guide.md), [limits.md](../limits.md),
and [mesh-links-design.md](../mesh-links-design.md) for full details.
