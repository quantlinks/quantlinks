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
}

impl<R: CommandRunner> PlatformHostOps for SystemHostOps<R> {
    fn add_route(&mut self, route: &str) -> Result<(), DaemonError> {
        #[cfg(target_os = "linux")]
        {
            self.run("ip", &["route", "replace", route])
        }
        #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
        {
            if route.contains(':') {
                self.run("route", &["-n", "add", "-inet6", route])
            } else {
                self.run("route", &["-n", "add", "-net", route])
            }
        }
        #[cfg(windows)]
        {
            Err(DaemonError::Io(format!(
                "Windows route programming for {route} requires the Phase 26 IP Helper backend"
            )))
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "freebsd",
            target_os = "openbsd",
            windows
        )))]
        {
            Err(DaemonError::Io(format!(
                "platform route programming for {route} is unavailable on this OS"
            )))
        }
    }

    fn remove_route(&mut self, route: &str) -> Result<(), DaemonError> {
        #[cfg(target_os = "linux")]
        {
            self.run("ip", &["route", "del", route])
        }
        #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
        {
            if route.contains(':') {
                self.run("route", &["-n", "delete", "-inet6", route])
            } else {
                self.run("route", &["-n", "delete", "-net", route])
            }
        }
        #[cfg(windows)]
        {
            Err(DaemonError::Io(format!(
                "Windows route programming for {route} requires the Phase 26 IP Helper backend"
            )))
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "freebsd",
            target_os = "openbsd",
            windows
        )))]
        {
            Err(DaemonError::Io(format!(
                "platform route programming for {route} is unavailable on this OS"
            )))
        }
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
        if enabled {
            if !self.firewall_installed {
                #[cfg(target_os = "linux")]
                {
                    self.run(
                        "iptables",
                        &[
                            "-I",
                            "FORWARD",
                            "1",
                            "-j",
                            "DROP",
                            "-m",
                            "comment",
                            "--comment",
                            "quantlinks-killswitch",
                        ],
                    )?;
                    self.run(
                        "ip6tables",
                        &[
                            "-I",
                            "FORWARD",
                            "1",
                            "-j",
                            "DROP",
                            "-m",
                            "comment",
                            "--comment",
                            "quantlinks-killswitch",
                        ],
                    )?;
                }
                #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
                {
                    self.run("pfctl", &["-E"])?;
                }
                #[cfg(windows)]
                {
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
                self.firewall_installed = true;
            }
        } else if self.firewall_installed {
            #[cfg(target_os = "linux")]
            {
                self.run(
                    "iptables",
                    &[
                        "-D",
                        "FORWARD",
                        "-j",
                        "DROP",
                        "-m",
                        "comment",
                        "--comment",
                        "quantlinks-killswitch",
                    ],
                )?;
                self.run(
                    "ip6tables",
                    &[
                        "-D",
                        "FORWARD",
                        "-j",
                        "DROP",
                        "-m",
                        "comment",
                        "--comment",
                        "quantlinks-killswitch",
                    ],
                )?;
            }
            #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
            {
                self.run("pfctl", &["-d"])?;
            }
            #[cfg(windows)]
            {
                self.run(
                    "netsh",
                    &[
                        "advfirewall",
                        "firewall",
                        "delete",
                        "rule",
                        "name=quantlinks-killswitch",
                    ],
                )?;
            }
            self.firewall_installed = false;
        }
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), DaemonError> {
        Ok(())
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
        self.set_firewall(false).map_err(|error| error.to_string())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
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
