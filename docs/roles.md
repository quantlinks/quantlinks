# Node roles and self-hostable network roles

## Node roles and surface matrix

`netd` advertises one role and exposes only the authority and surfaces valid
for that role. Requests for disallowed surfaces or workloads fail closed.

| Role | Purpose | Identity keys | Local API / Web admin | TUN VPN | Plugins | Site backend | Media | Relay | E0 parcel | Broadband |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `desktop` | Workstation / personal node | Node + user identity | Yes / Yes | Yes | Yes | Yes | Yes | Yes | Yes | Yes |
| `headless-relay` | Server or relay appliance | Node only | Yes / Yes | Yes | No | No | No | Yes | Yes | Yes |
| `appliance` | Fixed-function managed node | Node only | Yes / Yes | Yes | No | No | No | Yes | Yes | Yes |
| `field-relay` | E0 constrained-site relay | Node only | Yes / No | No | No | No | No | No | Yes | No |
| `ci` | Ephemeral test node | None persisted | Yes / No | No | No | No | No | No | No | No |

Registered workloads by role:

- `desktop`: `control-plane`, `site-gateway`, `blob-store`, `sync-room`,
  `media-engine`, `plugin-host`, `dtn-custody`, `relay-core`, `tun-vpn`.
- `headless-relay` and `appliance`: `control-plane`, `dtn-custody`,
  `relay-core`, `tun-vpn`.
- `field-relay`: `control-plane`, `dtn-custody`.
- `ci`: `control-plane`.

Field/E0 and constrained-parcel operation requires a signed spectrum
`PolicyBundle` with non-zero allowed duty cycle; supply it with
`netd --policy-bundle PATH` or a dedicated role binary. Without it, startup or
transmit fails closed. Web admin is disabled by default and only available on
roles with the web-admin surface when explicitly enabled on loopback.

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
- Telemetry ingest service (authenticated collector for opt-in public datasets)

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
asset. `./scripts/lint.sh assets` validates units/Tauri/installer assets, and
`./scripts/lint.sh rust` runs zero-account role smoke tests.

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
| Telemetry ingest | `quantlinks-telemetry-ingest` | run manually behind an authenticated tunnel/local bind (no default service unit) | `quantlinks-telemetry-ingest --help` |

Role binaries are built from the clean checkout with no account or vendor
service. Daemon-backed roles expose only their role profile surfaces;
`quantlinks-propagation` opens the E0 custody/DTN service and requires an
operator-signed spectrum policy for transmitting on air.
`quantlinks-update-server` serves signed manifests/artifacts from a local
directory over HTTP/static files (behind an operator TLS reverse proxy for
HTTPS publication), and `quantlinks-telemetry-collector` receives opt-in
OTLP/HTTP JSON posts and defensively redacts stored payloads. Telemetry remains
disabled by default. `quantlinks-telemetry-ingest` serves the authenticated
public telemetry collector endpoints over bounded plain HTTP/1.1 (default
loopback `127.0.0.1:4319`) with an admin-token file. Bind loopback or a
private network and terminate TLS at a reviewed reverse proxy, or place ingest
behind an authenticated tunnel. Admin enrollment includes
`POST /v1/admin/enroll-unlinkable` for rotating credentials. See
[observability-guide.md](observability-guide.md) and
[runbooks/telemetry-collector.md](runbooks/telemetry-collector.md) for the
protocol.

Role entrypoints share flags: `--state-dir` (default `quantlinks-role-state`),
`--socket`, `--session-file`, `--web-port`, `--gateway-port`, `--policy-bundle`
(repeatable), `--otlp-endpoint`, `--time-unix`, `--update-trust-root`,
`--update-channel`, `--update-source`, `--smoke`/`--check`, and `--help`. The
default gateway port is `9443` UDP. `netctl` exit codes are internal `1`,
usage/confirmation `2`, connection or credentials `3`, API error `4`, and
authorization `5`. See [programs.md](programs.md) and
[cli-reference.md](cli-reference.md).

The desktop shell (`quantlinks-desktop`) accepts `--state-dir`, `--role`,
`--session-file`, repeatable `--diagnostics-url NAME=URL`, and
`--diagnostics-smoke`. It is packaged as a signed Tauri app/bundle on macOS, an
NSIS installer on Windows, and `.deb`/`.rpm`/tarball packages on Linux. See
`packaging/README.md` and `docs/release-engineering.md`.

## Verification and conformance coverage

Every self-hostable role also has adversarial and conformance coverage: role
wire decoders are fuzzed (including `noq-proto` packet/UDP mutation),
property/formal gates cover E0/DTN/air/policy/auth/update state machines, and
`docs/vectors/services-v2.json` publishes CC BY 4.0 live-service boundary
vectors for gateway HTTP/3 headers, QUIC 0-RTT/control-auth, ceremony, DTN
custody/replay, media bundles, updates, and plugin resources. Reference update
server and telemetry collector paths remain local/opt-in with no vendor account,
and hardware energy/timing runs are explicit author-run measurements rather
than universal thresholds. See [verification.md](verification.md),
[limits.md](limits.md), and [threat-model.md](threat-model.md).
