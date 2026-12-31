# VPN groups (`vpn.*`)

The daemon runs signed VPN groups, membership sync, and the tunneling data
plane. Operations are listed in decision
[0044](../decisions/0044-vpn-groups-and-data-plane.md); the data plane stays
behind the per-platform VPN gate until packaged evidence is recorded.

- `vpn.status`, `vpn.list`, `vpn.get`, `vpn.limits` read state.
- `vpn.create {name, service_running?, peer?, grant?}` creates a group and
  optionally invites a contact in one command.
- `vpn.invite`, `vpn.cancel_invite`, `vpn.remove_member`, `vpn.set_grant`,
  `vpn.set_admin`, `vpn.set_service`, `vpn.disconnect_member`,
  `vpn.propose_transfer`, `vpn.accept_transfer`, `vpn.close_transfer`,
  `vpn.set_policy`, `vpn.accept_policy`, `vpn.delete`, and `vpn.leave`
  author signed events. Invitations, ownership transfers, and redirecting
  policies are decided through `requests.accept` / `requests.decline`.
- `vpn.connect` opens an overlay tunnel through the privileged TUN helper for
  an authorized member; `vpn.disconnect` releases it. Epoch changes close
  sessions and still-authorized members reconnect.
- `vpn.sync` asks members for missing history; heads also exchange on link-up
  and after every change.
