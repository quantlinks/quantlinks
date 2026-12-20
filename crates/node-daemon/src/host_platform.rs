//! Platform host-network backend for production `netd`.
//!
//! This backend performs real host route, firewall, and resolver programming
//! through a small injectable command runner and crash-safe resolver ownership
//! backend while keeping deterministic test doubles.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use std::process::Command;

use net_config::DnsMode;

use crate::error::DaemonError;
use crate::host::{HostNetwork, HostNetworkSnapshot, NetworkIntent};
use crate::resolver_host::SystemResolverHost;

/// Executes one host command.
pub trait CommandRunner: Send {
    /// Runs a program with arguments and fails on non-zero exit status.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic string when spawning or execution fails.
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String>;
}

/// Runs real host commands through `std::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|error| format!("{program}: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program} exited with status {status}"))
        }
    }
}

/// One validated host command plan.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlannedCommand {
    /// Executable name.
    program: &'static str,
    /// Validated command arguments.
    args: Vec<String>,
}

/// Host operating-system command dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostCommandOs {
    /// Linux iproute/iptables dialect.
    Linux,
    /// macOS route/pfctl dialect.
    MacOs,
    /// BSD route/pfctl dialect.
    Bsd,
    /// Windows PowerShell/netsh route and firewall dialect.
    Windows,
}

impl HostCommandOs {
    /// Returns the current compile-target OS dialect.
    const fn current() -> Option<Self> {
        if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else if cfg!(target_os = "macos") {
            Some(Self::MacOs)
        } else if cfg!(any(target_os = "freebsd", target_os = "openbsd")) {
            Some(Self::Bsd)
        } else if cfg!(windows) {
            Some(Self::Windows)
        } else {
            None
        }
    }
}

/// Validated route address family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteFamily {
    /// IPv4 route.
    V4,
    /// IPv6 route.
    V6,
}

/// Validates a CIDR route prefix and returns its family and canonical text.
fn validate_route_prefix(route: &str) -> Result<(RouteFamily, String), DaemonError> {
    let trimmed = route.trim();
    if trimmed != route
        || trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(DaemonError::Io(String::from(
            "route prefix must be a bounded non-whitespace CIDR",
        )));
    }
    let (address, prefix) = trimmed.split_once('/').ok_or_else(|| {
        DaemonError::Io(format!("route prefix {trimmed} must include a CIDR length"))
    })?;
    if address.parse::<core::net::Ipv4Addr>().is_ok() {
        let length = prefix
            .parse::<u8>()
            .map_err(|_| DaemonError::Io(format!("invalid IPv4 route prefix {trimmed}")))?;
        if length > 32 {
            return Err(DaemonError::Io(format!(
                "IPv4 route prefix length out of range: {trimmed}"
            )));
        }
        return Ok((RouteFamily::V4, format!("{address}/{length}")));
    }
    if address.parse::<core::net::Ipv6Addr>().is_ok() {
        let length = prefix
            .parse::<u8>()
            .map_err(|_| DaemonError::Io(format!("invalid IPv6 route prefix {trimmed}")))?;
        if length > 128 {
            return Err(DaemonError::Io(format!(
                "IPv6 route prefix length out of range: {trimmed}"
            )));
        }
        return Ok((RouteFamily::V6, format!("{address}/{length}")));
    }
    Err(DaemonError::Io(format!(
        "route prefix {trimmed} is not a valid IPv4/IPv6 CIDR"
    )))
}

/// Builds a validated route add/remove command for a host OS dialect.
fn route_command(os: HostCommandOs, add: bool, route: &str) -> Result<PlannedCommand, DaemonError> {
    let (family, normalized) = validate_route_prefix(route)?;
    match os {
        HostCommandOs::Linux => Ok(PlannedCommand {
            program: "ip",
            args: alloc::vec![
                String::from("route"),
                String::from(if add { "replace" } else { "del" }),
                normalized,
            ],
        }),
        HostCommandOs::MacOs | HostCommandOs::Bsd => Ok(PlannedCommand {
            program: "route",
            args: alloc::vec![
                String::from("-n"),
                String::from(if add { "add" } else { "delete" }),
                String::from(match family {
                    RouteFamily::V4 => "-net",
                    RouteFamily::V6 => "-inet6",
                }),
                normalized,
            ],
        }),
        HostCommandOs::Windows => {
            let next_hop = match family {
                RouteFamily::V4 => "0.0.0.0",
                RouteFamily::V6 => "::",
            };
            let command = if add {
                format!(
                    "New-NetRoute -DestinationPrefix '{normalized}' -NextHop '{next_hop}' -RouteMetric 1 -PolicyStore ActiveStore -ErrorAction Stop"
                )
            } else {
                format!(
                    "Remove-NetRoute -DestinationPrefix '{normalized}' -NextHop '{next_hop}' -Confirm:$false -ErrorAction SilentlyContinue"
                )
            };
            Ok(PlannedCommand {
                program: "powershell.exe",
                args: alloc::vec![
                    String::from("-NoProfile"),
                    String::from("-NonInteractive"),
                    String::from("-Command"),
                    command,
                ],
            })
        }
    }
}

/// Host programming operations behind [`PlatformHostNetwork`].
pub trait PlatformHostOps: Send {
    /// Adds a route prefix.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when programming fails.
    fn add_route(&mut self, route: &str) -> Result<(), DaemonError>;
    /// Removes a route prefix.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when programming fails.
    fn remove_route(&mut self, route: &str) -> Result<(), DaemonError>;
    /// Applies resolver mode.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when backend support is unavailable.
    fn apply_resolver(&mut self, mode: DnsMode) -> Result<(), DaemonError>;
    /// Applies kill-switch firewall state.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when programming fails.
    fn apply_firewall(&mut self, enabled: bool) -> Result<(), DaemonError>;
    /// Clears queued transmit work (drop/cancel hook).
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when the hook fails.
    fn clear_transmit_queue(&mut self) -> Result<(), DaemonError>;
}

/// System command-backed host operations.
pub struct SystemHostOps<R: CommandRunner = SystemCommandRunner> {
    /// Command execution hook.
    runner: R,
    /// Whether firewall rules are currently installed.
    firewall_installed: bool,
    /// Resolver ownership/restore state machine.
    resolver: SystemResolverHost,
}

impl Default for SystemHostOps<SystemCommandRunner> {
    fn default() -> Self {
        Self::new(SystemCommandRunner)
    }
}

impl<R: CommandRunner> fmt::Debug for SystemHostOps<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SystemHostOps")
            .field("firewall_installed", &self.firewall_installed)
            .field("resolver", &self.resolver)
            .finish_non_exhaustive()
    }
}

impl<R: CommandRunner> SystemHostOps<R> {
    /// Creates system host operations with an injected command runner.
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            firewall_installed: false,
            resolver: SystemResolverHost::for_current_os(),
        }
    }

    /// Replaces the resolver backend with a file-backed path (tests/containers).
    #[must_use]
    pub fn with_resolver_file(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.resolver = SystemResolverHost::for_file(path);
        self
    }

    /// Runs one command through the runner.
    fn run(&mut self, program: &str, args: &[&str]) -> Result<(), DaemonError> {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        self.runner.run(program, &owned).map_err(DaemonError::Io)
    }

    /// Runs one best-effort cleanup command, ignoring expected missing state.
    fn run_best_effort(&mut self, program: &str, args: &[&str]) {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let _result = self.runner.run(program, &owned);
    }

    /// Runs one validated host command plan.
    fn run_planned(&mut self, command: &PlannedCommand) -> Result<(), DaemonError> {
        self.runner
            .run(command.program, &command.args)
            .map_err(DaemonError::Io)
    }
}

impl<R: CommandRunner> PlatformHostOps for SystemHostOps<R> {
    fn add_route(&mut self, route: &str) -> Result<(), DaemonError> {
        let os = HostCommandOs::current().ok_or_else(|| {
            DaemonError::Io(format!(
                "platform route programming for {route} is unavailable on this OS"
            ))
        })?;
        let command = route_command(os, true, route)?;
        self.run_planned(&command)
    }

    fn remove_route(&mut self, route: &str) -> Result<(), DaemonError> {
        let os = HostCommandOs::current().ok_or_else(|| {
            DaemonError::Io(format!(
                "platform route programming for {route} is unavailable on this OS"
            ))
        })?;
        let command = route_command(os, false, route)?;
        self.run_planned(&command)
    }

    fn apply_resolver(&mut self, mode: DnsMode) -> Result<(), DaemonError> {
        self.resolver
            .apply_mode(mode)
            .map_err(|error| DaemonError::Io(error.to_string()))
    }

    #[allow(
        clippy::too_many_lines,
        reason = "platform firewall command matrix enumerates each supported OS"
    )]
    fn apply_firewall(&mut self, enabled: bool) -> Result<(), DaemonError> {
        #[cfg(target_os = "linux")]
        {
            for table in ["iptables", "ip6tables"] {
                self.run_best_effort(table, &["-D", "OUTPUT", "-j", "QUANTLINKS_KS"]);
                self.run_best_effort(table, &["-D", "FORWARD", "-j", "QUANTLINKS_KS"]);
                self.run_best_effort(table, &["-F", "QUANTLINKS_KS"]);
                self.run_best_effort(table, &["-X", "QUANTLINKS_KS"]);
                if enabled {
                    self.run(table, &["-N", "QUANTLINKS_KS"])?;
                    self.run(table, &["-A", "QUANTLINKS_KS", "-i", "lo", "-j", "ACCEPT"])?;
                    self.run(table, &["-A", "QUANTLINKS_KS", "-o", "lo", "-j", "ACCEPT"])?;
                    self.run(
                        table,
                        &["-A", "QUANTLINKS_KS", "-i", "tun+", "-j", "ACCEPT"],
                    )?;
                    self.run(
                        table,
                        &["-A", "QUANTLINKS_KS", "-o", "tun+", "-j", "ACCEPT"],
                    )?;
                    self.run(
                        table,
                        &[
                            "-A",
                            "QUANTLINKS_KS",
                            "-m",
                            "state",
                            "--state",
                            "ESTABLISHED,RELATED",
                            "-j",
                            "ACCEPT",
                        ],
                    )?;
                    self.run(table, &["-A", "QUANTLINKS_KS", "-j", "DROP"])?;
                    self.run(table, &["-I", "OUTPUT", "1", "-j", "QUANTLINKS_KS"])?;
                    self.run(table, &["-I", "FORWARD", "1", "-j", "QUANTLINKS_KS"])?;
                }
            }
        }
        #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
        {
            let rules_path = std::env::temp_dir().join(format!(
                "quantlinks-pf-killswitch-{}.conf",
                std::process::id()
            ));
            if enabled {
                let rules = "block drop all\npass quick on lo0 all\npass quick on utun all\n";
                std::fs::write(&rules_path, rules).map_err(|error| {
                    DaemonError::Io(format!("cannot write pf kill-switch rules: {error}"))
                })?;
                let path_text = rules_path.display().to_string();
                self.run("pfctl", &["-a", "quantlinks", "-f", &path_text])?;
                self.run("pfctl", &["-E"])?;
            } else {
                self.run_best_effort("pfctl", &["-a", "quantlinks", "-F", "rules"]);
                self.run_best_effort("pfctl", &["-d"]);
            }
            let _removed = std::fs::remove_file(&rules_path);
        }
        #[cfg(windows)]
        {
            let rule_names = [
                "quantlinks-killswitch-allow-loopback",
                "quantlinks-killswitch-allow-tunnel",
                "quantlinks-killswitch",
            ];
            for name in rule_names {
                self.run_best_effort(
                    "netsh",
                    &[
                        "advfirewall",
                        "firewall",
                        "delete",
                        "rule",
                        &format!("name={name}"),
                    ],
                );
            }
            if enabled {
                self.run(
                    "netsh",
                    &[
                        "advfirewall",
                        "firewall",
                        "add",
                        "rule",
                        "name=quantlinks-killswitch-allow-loopback",
                        "dir=out",
                        "action=allow",
                        "remoteip=127.0.0.1,::1",
                        "enable=yes",
                    ],
                )?;
                self.run(
                    "netsh",
                    &[
                        "advfirewall",
                        "firewall",
                        "add",
                        "rule",
                        "name=quantlinks-killswitch-allow-tunnel",
                        "dir=out",
                        "action=allow",
                        "interface=Quantlinks",
                        "enable=yes",
                    ],
                )?;
                self.run(
                    "netsh",
                    &[
                        "advfirewall",
                        "firewall",
                        "add",
                        "rule",
                        "name=quantlinks-killswitch",
                        "dir=out",
                        "action=block",
                        "enable=yes",
                    ],
                )?;
            }
        }
        self.firewall_installed = enabled;
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), DaemonError> {
        Err(DaemonError::Unsupported(String::from(
            "host transmit-queue clearing is not supported by the platform backend",
        )))
    }
}

/// Stateful production host-network implementation.
pub struct PlatformHostNetwork {
    /// Host programming operations.
    ops: Box<dyn PlatformHostOps>,
    /// Installed route prefixes.
    routes: BTreeSet<String>,
    /// Current resolver mode.
    resolver: DnsMode,
    /// Whether kill-switch firewall state is active.
    firewall_enabled: bool,
    /// Active transfers (runtime hook state).
    active_transfers: usize,
    /// Active tunnel ids (runtime hook state).
    tunnels: BTreeSet<String>,
    /// Whether DHT/service announcements are active.
    announced: bool,
    /// Transmit queue depth (runtime hook state).
    transmit_queue_depth: usize,
}

impl fmt::Debug for PlatformHostNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformHostNetwork")
            .field("routes", &self.routes.len())
            .field("resolver", &self.resolver)
            .field("firewall_enabled", &self.firewall_enabled)
            .finish_non_exhaustive()
    }
}

impl Default for PlatformHostNetwork {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformHostNetwork {
    /// Creates a production platform host network using system commands.
    #[must_use]
    pub fn new() -> Self {
        Self::with_ops(Box::new(SystemHostOps::default()))
    }

    /// Creates a platform host network with injected operations (tests).
    #[must_use]
    pub fn with_ops(ops: Box<dyn PlatformHostOps>) -> Self {
        Self {
            ops,
            routes: BTreeSet::new(),
            resolver: DnsMode::Disabled,
            firewall_enabled: false,
            active_transfers: 0,
            tunnels: BTreeSet::new(),
            announced: false,
            transmit_queue_depth: 0,
        }
    }

    /// Applies resolver mode if it differs from current state.
    fn set_resolver(&mut self, resolver: DnsMode) -> Result<(), DaemonError> {
        if self.resolver != resolver {
            self.ops.apply_resolver(resolver)?;
            self.resolver = resolver;
        }
        Ok(())
    }

    /// Applies firewall mode if it differs from current state.
    fn set_firewall(&mut self, enabled: bool) -> Result<(), DaemonError> {
        if self.firewall_enabled != enabled {
            self.ops.apply_firewall(enabled)?;
            self.firewall_enabled = enabled;
        }
        Ok(())
    }
}

impl HostNetwork for PlatformHostNetwork {
    fn apply_network_state(&mut self, intent: &NetworkIntent) -> Result<(), DaemonError> {
        let desired: BTreeSet<String> = intent.routes.iter().cloned().collect();
        let removed: Vec<String> = self
            .routes
            .iter()
            .filter(|route| !desired.contains(*route))
            .cloned()
            .collect();
        let added: Vec<String> = desired
            .iter()
            .filter(|route| !self.routes.contains(*route))
            .cloned()
            .collect();
        for route in removed {
            self.ops.remove_route(&route)?;
            let _removed = self.routes.remove(&route);
        }
        for route in added {
            self.ops.add_route(&route)?;
            let _inserted = self.routes.insert(route);
        }
        self.set_resolver(intent.resolver)?;
        self.set_firewall(intent.firewall_enabled)?;
        Ok(())
    }

    fn snapshot(&self) -> Result<HostNetworkSnapshot, DaemonError> {
        Ok(HostNetworkSnapshot {
            routes: self.routes.iter().cloned().collect(),
            resolver: self.resolver,
            firewall_enabled: self.firewall_enabled,
            active_transfers: self.active_transfers,
            tunnels: self.tunnels.iter().cloned().collect(),
            announced: self.announced,
            transmit_queue_depth: self.transmit_queue_depth,
        })
    }

    fn abort_transfers(&mut self) -> Result<(), String> {
        self.active_transfers = 0;
        Ok(())
    }

    fn teardown_tunnels(&mut self) -> Result<(), String> {
        self.tunnels.clear();
        Ok(())
    }

    fn unannounce(&mut self) -> Result<(), String> {
        self.announced = false;
        Ok(())
    }

    fn restore_host_routing(&mut self) -> Result<(), String> {
        let routes: Vec<String> = self.routes.iter().cloned().collect();
        for route in routes {
            self.ops
                .remove_route(&route)
                .map_err(|error| error.to_string())?;
            let _removed = self.routes.remove(&route);
        }
        Ok(())
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        // Always ask the backend to restore/repair: a new daemon process has a
        // clean in-memory snapshot that cannot tell whether a crashed previous
        // process left an owned resolver file or NRPT rule behind.
        self.ops
            .apply_resolver(DnsMode::Disabled)
            .map_err(|error| error.to_string())?;
        self.resolver = DnsMode::Disabled;
        Ok(())
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        // Always issue the disable/cleanup path: a new daemon process cannot
        // trust its in-memory flag to know whether stale rules exist on the host.
        self.ops
            .apply_firewall(false)
            .map_err(|error| error.to_string())?;
        self.firewall_enabled = false;
        Ok(())
    }

    fn cleanup_orphan_host_state(&mut self, firewall_desired: bool) -> Result<(), DaemonError> {
        if !firewall_desired {
            self.ops.apply_firewall(false)?;
            self.firewall_enabled = false;
        }
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        if self.transmit_queue_depth == 0 {
            return Ok(());
        }
        self.ops
            .clear_transmit_queue()
            .map_err(|error| error.to_string())?;
        self.transmit_queue_depth = 0;
        Ok(())
    }
}

impl PlatformHostNetwork {
    /// Seeds runtime hook state for tests.
    pub fn seed_runtime_activity(
        &mut self,
        transfers: usize,
        tunnels: &[&str],
        queue_depth: usize,
        announced: bool,
    ) {
        self.active_transfers = transfers;
        self.tunnels = tunnels.iter().map(|tunnel| (*tunnel).to_string()).collect();
        self.transmit_queue_depth = queue_depth;
        self.announced = announced;
    }
}

#[cfg(test)]
mod tests {
    use super::{HostCommandOs, PlannedCommand, RouteFamily, route_command, validate_route_prefix};
    use alloc::string::String;

    #[test]
    fn route_plans_cover_all_platform_dialects_and_escape_safely() {
        let expected_linux_add = PlannedCommand {
            program: "ip",
            args: alloc::vec![
                String::from("route"),
                String::from("replace"),
                String::from("10.0.0.0/8"),
            ],
        };
        assert_eq!(
            route_command(HostCommandOs::Linux, true, "10.0.0.0/8").unwrap(),
            expected_linux_add
        );
        assert_eq!(
            route_command(HostCommandOs::Linux, false, "fd00::/8")
                .unwrap()
                .args,
            alloc::vec![
                String::from("route"),
                String::from("del"),
                String::from("fd00::/8"),
            ]
        );
        let macos = route_command(HostCommandOs::MacOs, true, "fd00::/8").unwrap();
        assert_eq!(macos.program, "route");
        assert_eq!(
            macos.args,
            alloc::vec![
                String::from("-n"),
                String::from("add"),
                String::from("-inet6"),
                String::from("fd00::/8"),
            ]
        );
        let windows_add = route_command(HostCommandOs::Windows, true, "10.0.0.0/8").unwrap();
        assert_eq!(windows_add.program, "powershell.exe");
        assert!(
            windows_add
                .args
                .get(3)
                .is_some_and(|script| script.contains("New-NetRoute")
                    && script.contains("10.0.0.0/8")
                    && script.contains("0.0.0.0"))
        );
        let windows_remove = route_command(HostCommandOs::Windows, false, "fd00::/8").unwrap();
        assert!(windows_remove.args.get(3).is_some_and(
            |script| script.contains("Remove-NetRoute")
                && script.contains("fd00::/8")
                && script.contains("'::'")
        ));
    }

    #[test]
    fn route_validation_rejects_injection_and_malformed_prefixes() {
        assert_eq!(
            validate_route_prefix("10.0.0.0/8").unwrap(),
            (RouteFamily::V4, String::from("10.0.0.0/8"))
        );
        for invalid in [
            "",
            "10.0.0.0",
            "10.0.0.0/33",
            "fd00::/129",
            "not-a-route",
            "10.0.0.0/8; calc.exe",
            "10.0.0.0/8' -Command 'x",
            "10.0.0.0/8\n",
            "10.0.0.0/8 extra",
        ] {
            assert!(
                validate_route_prefix(invalid).is_err(),
                "invalid route accepted: {invalid:?}"
            );
            assert!(route_command(HostCommandOs::Windows, true, invalid).is_err());
        }
    }
}
