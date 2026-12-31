# Lifecycle and controls (`lifecycle.*`, `controls.*`)

`lifecycle.status` reports shutdown state, managed-by manager, emergency-stop
latch, connectivity, and service description. `lifecycle.shutdown {reason?}`
runs the daemon shutdown sequence and exits; `lifecycle.clear_emergency_stop
{confirm, resume?}` clears the latch after confirmation; `lifecycle.rotate_logs`
rotates the log; `lifecycle.set_autostart {enabled}` updates the per-user
service definition. Termination signals use the same graceful path.

The per-user service is managed by `netd service
<ensure|install|uninstall|start|stop|restart|status|render> --state-dir DIR`;
managers are launchd, systemd user units, or Windows Task Scheduler, with a
detached fallback in containers.

`controls` exposes `delegations.list`, `delegations.add`,
`delegations.dismiss`, `workloads.list`, `workloads.start`, `workloads.stop`,
and `workloads.restart`. Stopping a workload gates its backing service and
features; control-plane and other required workloads report why they cannot
stop.
