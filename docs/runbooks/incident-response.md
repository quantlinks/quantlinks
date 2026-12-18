# Runbook: incident response

Respond to a suspected key compromise, malicious peer/plugin, policy refusal,
or unexpected destructive action on a quantlinks node.

## Immediate containment

1. Preserve evidence: bounded log tail (`netctl logs --max-lines 500`), qlog
   snapshots, event subscription records, and the crash journal. Do not print
   tokens, private keys, or plaintext payloads into tickets; support bundles are
   redacted by default and reviewed before export.
2. Trigger `netctl emergency-stop --confirm` if active transfers, tunnels, or
   plugins must stop immediately. Emergency stop aborts workloads, tears down
   tunnels, restores routes/resolver/firewall, preserves identity and the
   regulatory/airtime ledger, and is idempotent.
3. Revoke compromised local sessions/capabilities through the single session
   revocation mechanism; scoped revocations take effect for future use
   immediately. Rotate keys per the identity-rotation runbook.
4. Disable `netd --web` (it is off by default); if remote admin was enabled,
   rotate the loopback launch token by restarting the daemon after patching.

## Triage

5. Identify the affected role/surface (`netctl status --json`): field E0 nodes
   expose only local API and parcel/E0 surfaces; verify no plugin/TUN/site
   surface was mistakenly enabled.
6. Check signed policy provenance and suite status (`netctl policy explain`,
   `netctl crypto status`); reject/restart if policy or suite floor was
   weakened.
7. Inspect the update counter and manifest verification result; a replay,
   rollback, or unverified manifest is a release-integrity incident—do not
   apply it and notify the release-key holders.
8. Review plugin token scopes and resource accounting; quarantine or stop
   offending plugin workloads with explicit confirmation.

## Recovery and follow-up

9. Repair host network state per the orphaned-route recovery runbook, verify
   peer paths, and re-enable only services required by the node role.
10. Record timeline, affected keys/capabilities, containment actions, and
    evidence hashes. Publish a post-incident report without secret material.
11. If a release-signing key may be compromised, use the offline HSM ceremony
    to rotate the trust root, publish a new signed release, and revoke the old
    root through policy. CI never stores signing private keys.
