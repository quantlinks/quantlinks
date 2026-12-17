# Node roles and self-hostable network roles

## Node roles

`netd` advertises one role and exposes only the authority and surface valid for
it.

| Role | Purpose | Identity keys | Surface |
| --- | --- | --- | --- |
| **Desktop** | Workstation / personal node | Node key + user identity key | Full workloads, UI, plugins |
| **HeadlessRelay** | Server or relay appliance | Node key | Control plane, relay, no desktop UI |
| **FieldRelay** | E0 constrained-site relay | Node key only | E0 parcel/radio only; no TUN, VPN, plugin runtime, site backend, or user identity |
| **Appliance** | Fixed-function managed node | Node key | Role-appropriate control plane |
| **CI** | Ephemeral test node | None persisted | Test workloads only |

## Self-hostable network roles

Every role below has a published reference implementation under AGPL-3.0-only
in this repository. A role that exists only as a hosted service is a design
defect.

- Transport node (peer)
- Relay (NAT traversal and forwarding)
- Gateway (`net-web` HTTP/3 gateway and `netd --web` administration)
- Bootstrap / DHT node
- Propagation / custody node (E0 store-and-forward)
- Identity and key-recovery tooling
- Update server (signed manifests and artifacts)
- Telemetry collector (operator-chosen OTLP endpoint, opt-in only)

## Commons invariants

- Every role is self-hostable from published source with no vendor account.
- No open-core split and no feature reserved for a paid tier.
- No protocol-level meter, mandatory paid relay, or metered identity.
- No mandatory account or central attestation.
- Gateways and relays are untrusted; zero-gateway operation is the default and
  is tested.
- Telemetry is opt-in, endpoint-neutral, and disabling it leaves the product
  fully functional.
- Support bundles are assembled locally, redacted, and reviewed before export.
