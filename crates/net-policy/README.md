# quantlinks-net-policy

Signed, versioned deployment `PolicyBundle`s with restrict-only merge,
provenance/explain types, and constraint-class reference bundles.

- `PolicyBundle` (serde + JSON Schema via `schemars`) covers spectrum,
  residency, features, distribution, and locale constraints. Cryptography is
  not a policy dimension: `suite_floor` may only be raised, never lowered.
- `PolicyBundle::merge_restrictive` enforces restrict-only merging: child
  allow-lists must be subsets, deny-lists must retain parent denials, upper
  bounds must tighten, required booleans cannot be disabled, and scalar
  defaults cannot change a parent-set value.
- `EffectivePolicy` tracks `PolicyProvenance` and produces `ExplainValue`
  outputs (`explain_suite_floor`, `explain_max_duty_cycle`).
- `SignedPolicyBundle` signs the canonical JSON payload with ML-DSA-87 through
  `net-auth`/`net-crypto` and verifies issuer DID + signature + validation.
- Reference bundles live in `bundles/` named by constraint class:
  `restricted-egress`, `high-duty-cycle`, `deep-space`.

See `docs/policy.md` for schema and preset documentation.
