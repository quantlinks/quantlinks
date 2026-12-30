# Transfers (`transfers.*`)

The daemon owns file offers, acceptance, cancellation, quarantine, saved-file
records, and attachment links. Call through `WorkflowCall` or `netctl workflow
transfers.<op>`.

- `transfers.limits.get` returns the single published limit set.
- `transfers.send` starts an outgoing offer (or sends an attachment or note
  payload); offers wait in `pending` until the recipient accepts unless the
  contact enables auto-accept.
- `transfers.list` / `transfers.get` return records with direction, state,
  progress, descriptor, verification, linked message, and saved-file state.
- `transfers.accept`, `transfers.decline`, and `transfers.cancel` change an
  offer; both sides can cancel and retries continue until acknowledged.
- Received bytes enter quarantine, verify size, digest, and content ID, and
  are promoted only after durable storage. Re-verification runs on restart.
- `transfers.files.list`, `transfers.files.get`, `transfers.read`,
  `transfers.save`, `transfers.remove`, and `transfers.release` manage saved
  files and message attachment references. Removing a saved file leaves a
  non-clickable placeholder in every message that referenced it and deletes
  bytes when the last reference is gone.

Blocked peers are refused before offers enter storage and pending requests are
cancelled on block. See [chat.md](chat.md) for message attachment operations.
