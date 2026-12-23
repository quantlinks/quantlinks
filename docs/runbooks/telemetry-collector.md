# Telemetry collector operation

This runbook covers deploying and operating the authenticated telemetry ingest
service: TLS/reverse-proxy placement, admin credential enrollment and
revocation, public-data correction, and disabling publication.

## Deployment and TLS

`quantlinks-telemetry-ingest` serves plain HTTP/1.1 with bounded bodies and
headers. Bind it to loopback or a private network and terminate TLS at a
reviewed reverse proxy; never expose the raw HTTP listener to the public
internet. Example loopback configuration:

```sh
quantlinks-telemetry-ingest --listen 127.0.0.1:4319 \
  --window-ms 3600000 --threshold 2 \
  --admin-token-file /etc/quantlinks/ingest-admin-token.hex
```

Or let `netd` host the same ingest core from configuration:

```toml
[telemetry]
ingest_enabled = true
ingest_listen = "127.0.0.1:4319"
ingest_window_ms = 3600000
ingest_threshold = 2
ingest_admin_token_file = "/etc/quantlinks/ingest-admin-token.hex"
public_submit_url = "http://127.0.0.1:4319"
```

The config change requires a `netd` restart. Check `netctl telemetry
ingest-status` or the Diagnostics **Telemetry ingest** card after restart.

## Enrollment and credential revocation

Enroll a node with the admin token and a rotating unlinkable credential:

```sh
curl -fsS -X POST http://127.0.0.1:4319/v1/admin/enroll-unlinkable \
  -H "x-quantlinks-admin-token: $(cat /etc/quantlinks/ingest-admin-token.hex)" \
  -H 'Content-Type: application/json' \
  -d '{"public_key_hex":"<ml-dsa-87-public-key-hex>","expires_at_ms":1800000000000}'
```

Revoke a credential immediately when a device is lost, rotated, or suspected
compromised:

```sh
curl -fsS -X POST http://127.0.0.1:4319/v1/admin/revoke \
  -H "x-quantlinks-admin-token: $(cat /etc/quantlinks/ingest-admin-token.hex)" \
  -H 'Content-Type: application/json' \
  -d '{"credential_id":"<32-hex-credential-id>"}'
```

Rotate the admin token file and restart the service if the admin token leaks.
The daemon-side node client stores its rotating ephemeral seed in
`<state-dir>/telemetry-credential.json` with owner-only permissions.

## Disabling publication

Owner publication consent is revoked immediately through the Diagnostics
**Telemetry consent** card or:

```sh
netctl --state-dir "$STATE" --role desktop telemetry revoke
```

Revocation stops future export/publication and purges queued batches
immediately. To stop accepting all submissions, stop the ingest service
(`netctl`/service manager or disable `telemetry.ingest_enabled` and restart
`netd`). Published aggregates already read from the public dataset endpoint
cannot be recalled.

## Correcting published data

1. Revoke the affected credential(s) and stop ingest if submissions may be
   invalid.
2. Recompute or remove the affected aggregation window from collector state;
   do not attempt to silently replace an already-published aggregate without
   recording an incident note.
3. Publish a correction notice for the affected window and retain the old and
   corrected values in the operator incident record.
4. Re-enable ingest only after the offending credential is revoked and the
   threshold/window configuration is reviewed.

## Compromise response

If collector state, the admin token, or the host is suspected compromised:
stop the service, rotate the admin token, revoke all enrolled credentials,
preserve bounded logs/audit records, and rebuild the collector from a clean
checkout. Follow [incident-response.md](incident-response.md) for reporting and
evidence handling.
