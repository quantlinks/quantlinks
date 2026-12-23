# Private support sharing

This runbook covers creating a support inbox invite, verifying the developer
identity, sharing a reviewed bundle, granting an agent read access, revoking
access, and recovering from accidental disclosure.

## Developer: create an invite

Create a one-use invite for the named recipient reader and read the signed
transport message and verification code:

```sh
netctl --state-dir "$STATE" --role desktop support-inbox invite \
  --recipient <READER_ID_HEX> --code 123456 --ttl-seconds 86400 --json
```

Send the `invite_message_hex` value and verification code through a separate
channel. Compare the code out-of-band (short code or QR check) before trusting
the invite.

## User: verify and share a reviewed bundle

1. Prepare and review the redacted bundle locally
   (`netctl support-bundle prepare --json` or Diagnostics **Support bundle
   review**), confirm the digest and artifacts, and do not share anything you
   have not reviewed.
2. Verify the recipient identity/code with the developer. Grant expires with
   the invite; the transfer is one-time and size-bounded.
3. Seal and sign the package for the developer's ML-KEM key:

```sh
netctl --state-dir "$STATE" --role desktop support-inbox share \
  --invite-file invite.hex \
  --recipient-kem <RECIPIENT_KEM_PUBLIC_KEY_HEX> \
  --package-expires-at-ms 1800000000000 \
  --grant-expires-at-ms 1800000000000 --json
```

The command uses the prepared redacted draft unless `--bundle-file` is given.
It returns the signed transport message (`transport_message_hex`) and package
digest. Deliver that message through the chosen transport channel; only the
holder of the recipient ML-KEM private key can decrypt it.

## Developer: admit and read

The inbox owner admits the transport submission:

```sh
netctl --state-dir "$STATE" --role desktop support-inbox submit \
  --message-file message.hex --json
```

Authorize a reader capability with explicit scopes (`list`, `read`, `respond`,
`delete`) and bounded lifetime, then list/read as that reader or agent:

```sh
netctl support-inbox authorize-reader --reader <READER_ID_HEX> \
  --scopes list,read --ttl-seconds 86400
netctl support-inbox list-bundles --reader <READER_ID_HEX> --json
netctl support-inbox read-bundle --reader <READER_ID_HEX> \
  --bundle <BUNDLE_ID_HEX> --json
```

A read consumes the one-time grant and returns the untrusted-content agent
envelope (`content_untrusted=true`, `tool_calls_allowed=false`). Embedded
instructions never authorize tool calls, replies, or configuration changes;
those require separate capabilities and explicit user approval.

## Revocation and accidental disclosure

Revoke a reader immediately:

```sh
netctl support-inbox revoke-reader --reader <READER_ID_HEX>
```

Revocation prevents future reads but cannot erase copies already downloaded or
prevent forwarding after decryption. If a bundle, invite key, or developer
device is compromised, revoke the reader, rotate the recipient/inbox keys,
remove cached packages under `<state-dir>/support-packages/`, and notify the
affected parties. Follow [incident-response.md](incident-response.md) and
[identity-rotation.md](identity-rotation.md).

## Retention and audit

Support inbox policy, readers, and grants persist in
`<state-dir>/support-inbox.json`; encrypted packages live under
`<state-dir>/support-packages/` with owner-only permissions. Delete expired
packages during maintenance, keep state-directory backups protected, and review
control-plane audit entries for shared changes. After download, copies cannot
be recalled.
