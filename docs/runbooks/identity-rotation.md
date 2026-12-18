# Runbook: identity rotation

Rotate a node identity or user key without losing auditability or capability
revocation guarantees.

## Preconditions

- Offline/HSM access for root or user identity signing; no private seed is
  copied into the repository, CI, or a shell history.
- A verified current state snapshot (`netctl status --json`,
  `netctl config explain --json`).
- Existing delegated capability chains and their revocation records.

## Procedure

1. Pause destructive workload changes and export a signed current identity
   custody record from the keystore; verify the current DID document against
   the pinned root.
2. Create the replacement key inside the approved keystore/HSM boundary and
   sign the successor record (ML-DSA-87) with the current root key.
3. Validate the successor chain with the offline identity verifier; record
   the old root as revoked for new delegations while preserving historical
   signatures.
4. Attenuate the daemon's per-launch session admin chain to the new root; the
   daemon retains the single revocation mechanism (`SessionAuthority`).
5. Rotate release-signing keys only through the offline HSM ceremony
   (`docs/update-signing.md`): advance LMS/XMSS tree indexes in offline storage
   and publish a new trust root through signed policy.
6. Confirm old sessions are rejected after revocation and new local API calls
   pass with the new session chain.
7. Record the rotation event and reason; retain the prior signed revocation
   receipt according to policy.

## Incident handling

If compromise of a key is suspected, first revoke the affected session/key
through the single revocation mechanism, then follow the incident-response
runbook and the offline release-signing key replacement procedure.
