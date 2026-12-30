# Status, policy, and authorization (`status.*`, `policy.*`, `authz`)

`connection.status`, `contact.list`/`contacts.list`, and
`status.snapshot` carry typed reachability, measured latency, queue depths,
effective VPN capabilities, and `unknown` for unmeasured fields. `events.list`
and `events.poll` emit bounded event batches with stable classes and codes
(`errors.list`).

`policy.list`, `policy.block`, `policy.unblock`, and `policy.auto_accept`
manage endpoint-keyed blocks and per-contact auto-accept; legacy name blocks
remain effective for matching unverified messages.

`telemetry.*`, `support.*`, `updates.*`, and `owner.get` implement the
authorization flows from decision
[0047](../decisions/0047-client-daemon-boundary.md): owner step-up with
daemon-set expiry, support verification codes from the inbox identity with a
bound `support:consume` scope, scheduled update checks and reviewed-manifest
apply, and one read-only owner overview.
