# Workloads, delegations, and sync folders

Workload start/stop gates the real backing services and workflow features
(`sites`, `shares`, `sync`, `media`, `vpn`, plugins, DTN custody, and relay).
`netd` records each action and lists workloads that cannot be stopped with the
reason.

Delegation records accept the documented actions and roles, are validated on
add, never grant authority by themselves, and revocation is labelled
`delegations.dismiss`.

Sync folders (`sync.*`, see [sync.md](sync.md)) issue redeemable expiring
invites, exchange documents between members over the peer channel, apply the
chosen conflict policy at the owner, and reconcile bound directories.

# Settings and setup (`settings.*`)

`settings.presets.list`, `settings.get`, `settings.set`, `settings.batch`,
`settings.preview`, and `settings.apply` expose typed single-setting changes
that can clear values, report live-versus-restart applicability, and persist
restart-required changes. `settings.setup.get`, `settings.setup.preview`, and
`settings.setup.apply` start from current config and record completion with
the apply; already-configured nodes count as onboarded. Profiles use a real
TOML parser: `settings.profiles.list`, `settings.profile.save`,
`settings.profile.apply`, and `settings.profile.delete`. See
[settings.md](settings.md).
