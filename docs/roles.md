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

## Runnable role entrypoints and service assets

Every self-hostable role ships a dedicated entrypoint and a service or helper
asset. `./scripts/lint.sh assets` validates the units/Tauri/installer assets,
and `./scripts/lint.sh rust` runs the zero-account role smoke tests.

| Role | Entrypoint | Service / helper asset | Smoke command |
| --- | --- | --- | --- |
| Transport node | `quantlinks-transport` | `packaging/systemd/quantlinks-transport.service` | `quantlinks-transport --smoke` |
| Relay / forwarding | `quantlinks-relay` | `packaging/systemd/quantlinks-relay.service` | `quantlinks-relay --smoke` |
| Gateway / web admin | `quantlinks-gateway` | `packaging/systemd/quantlinks-gateway.service` | `quantlinks-gateway --smoke` |
| Bootstrap / DHT | `quantlinks-bootstrap` | `packaging/systemd/quantlinks-bootstrap.service` | `quantlinks-bootstrap --smoke` |
| Propagation / custody | `quantlinks-propagation` | `packaging/systemd/quantlinks-propagation.service` | `quantlinks-propagation --smoke` |
| Identity / recovery | `quantlinks-identity` | `packaging/identity/quantlinks-identity.sh` | `quantlinks-identity --smoke` |
| Update server | `quantlinks-update-server` | `packaging/systemd/quantlinks-update-server.service` | `quantlinks-update-server --smoke` |
| Telemetry collector | `quantlinks-telemetry-collector` | `packaging/systemd/quantlinks-telemetry-collector.service` (gated by `/etc/quantlinks/telemetry-enabled`) | `quantlinks-telemetry-collector --smoke` |

Role binaries are built from the clean checkout with no account or vendor
service. Daemon-backed roles expose only their role profile surfaces; the
propagation role opens the E0 custody/DTN service and requires an operator
signed spectrum policy for transmitting on air. `quantlinks-update-server`
serves signed manifests/artifacts from a local directory over HTTP/static files
(run behind an operator TLS reverse proxy for HTTPS publication), and
`quantlinks-telemetry-collector` receives opt-in OTLP/HTTP JSON posts and
defensively redacts stored payloads. Telemetry remains disabled by default.

The desktop shell is packaged as a signed Tauri app/bundle on macOS, an NSIS
installer on Windows, and `.deb`/`.rpm`/tarball packages on Linux. See
`packaging/README.md` and `docs/release-engineering.md`.

## Verification and conformance coverage

Every self-hostable role also has adversarial and conformance coverage: role
wire decoders are fuzzed (including real `noq-proto` packet/UDP mutation),
property/formal gates cover E0/DTN/air/policy/auth/update state machines, and
`docs/vectors/services-v2.json` publishes CC BY 4.0 live-service boundary
vectors for gateway HTTP/3 headers, QUIC 0-RTT/control-auth, ceremony, DTN
custody/replay, media bundles, updates, and plugin resources. Reference update
server and telemetry collector paths remain local/opt-in with no vendor account,
and hardware energy/timing runs are explicit author-run measurements rather
than universal thresholds. See `docs/verification.md` and
`docs/threat-model.md`.
