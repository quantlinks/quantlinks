// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Platform host-network backend for production `netd`.
//!
//! This backend performs real host route, firewall, and resolver programming
//! through a small injectable command runner and crash-safe resolver ownership
//! backend while keeping deterministic test doubles.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use core::fmt;
use std::process::Command;

use net_config::DnsMode;
use net_vpn::VpnPrefix;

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

    /// Runs a read-only query and captures its standard output.
    ///
    /// The default implementation reports that query output is unavailable so
    /// lightweight test runners only need to implement mutating commands.
    ///
    /// # Errors
    ///
    /// Returns a diagnostic string when spawning, execution, or decoding fails.
    fn query(&mut self, _program: &str, _args: &[String]) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// Runs real host commands through `std::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            if detail.is_empty() {
                Err(format!("{program} exited with status {}", output.status))
            } else {
                Err(format!(
                    "{program} exited with status {}: {detail}",
                    output.status
                ))
            }
        }
    }

    fn query(&mut self, program: &str, args: &[String]) -> Result<Option<String>, String> {
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            if detail.is_empty() {
                return Err(format!("{program} exited with status {}", output.status));
            }
            return Err(format!(
                "{program} exited with status {}: {detail}",
                output.status
            ));
        }
        String::from_utf8(output.stdout)
            .map(Some)
            .map_err(|_| format!("{program} produced non-UTF-8 output"))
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
        reject_default_route(trimmed)?;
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
        reject_default_route(trimmed)?;
        return Ok((RouteFamily::V6, format!("{address}/{length}")));
    }
    Err(DaemonError::Io(format!(
        "route prefix {trimmed} is not a valid IPv4/IPv6 CIDR"
    )))
}

/// Rejects IPv4/IPv6 default routes before host programming.
fn reject_default_route(route: &str) -> Result<(), DaemonError> {
    match VpnPrefix::parse(route) {
        Ok(prefix) if prefix.is_default_route() => Err(DaemonError::Io(format!(
            "VPN default routes are not allowed: {route}"
        ))),
        Ok(_) => Ok(()),
        Err(_) => Err(DaemonError::Io(format!(
            "route prefix {route} is not a valid IPv4/IPv6 CIDR"
        ))),
    }
}

/// Parses one route prefix into canonical `network/prefix-length` text.
fn canonical_cidr_prefix(text: &str) -> Option<String> {
    let (raw_address, raw_length) = text.split_once('/')?;
    let address_text = raw_address.split('%').next()?;
    let length = raw_length.parse::<u8>().ok()?;
    match address_text.parse::<core::net::IpAddr>().ok()? {
        core::net::IpAddr::V4(v4) => {
            let shift = 32_u32.checked_sub(u32::from(length))?;
            let mask = u32::MAX.checked_shl(shift).unwrap_or(0);
            let network = core::net::Ipv4Addr::from(u32::from(v4) & mask);
            Some(format!("{network}/{length}"))
        }
        core::net::IpAddr::V6(v6) => {
            let shift = 128_u32.checked_sub(u32::from(length))?;
            let mask = u128::MAX.checked_shl(shift).unwrap_or(0);
            let network = core::net::Ipv6Addr::from(u128::from(v6) & mask);
            Some(format!("{network}/{length}"))
        }
    }
}

/// Expands a `netstat -rn` destination token into canonical CIDR text.
fn netstat_destination_prefix(token: &str) -> Option<String> {
    if let Some(canonical) = canonical_cidr_prefix(token) {
        return Some(canonical);
    }
    if token == "default" {
        return Some(String::from("0.0.0.0/0"));
    }
    let parts: Vec<&str> = token.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    if !parts
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    let mut octets = [0_u8; 4];
    for (index, part) in parts.iter().enumerate() {
        let value = part.parse::<u8>().ok()?;
        if let Some(slot) = octets.get_mut(index) {
            *slot = value;
        }
    }
    let length = u8::try_from(parts.len().saturating_mul(8)).ok()?;
    let address = core::net::Ipv4Addr::from(octets);
    canonical_cidr_prefix(&format!("{address}/{length}"))
}

/// Returns whether one line's first token matches the canonical expected prefix.
fn route_line_matches(
    output: &str,
    expected_prefix: &str,
    parser: fn(&str) -> Option<String>,
) -> bool {
    let Some(expected) = parser(expected_prefix) else {
        return false;
    };
    output.lines().any(|line| {
        let Some(token) = line.split_whitespace().next() else {
            return false;
        };
        parser(token).is_some_and(|candidate| candidate == expected)
    })
}

/// Returns whether `iptables -S` output has the complete kill-switch chain.
fn iptables_kill_switch_present(output: &str) -> bool {
    let lines: Vec<&str> = output.lines().map(str::trim).collect();
    let has_chain = lines.contains(&"-N QUANTLINKS_KS");
    let has_drop = lines.iter().any(|line| {
        line.starts_with("-A QUANTLINKS_KS ") && line.split_whitespace().last() == Some("DROP")
    });
    let has_output_jump = lines.iter().any(|line| {
        line.starts_with("-A OUTPUT ") && line.split_whitespace().last() == Some("QUANTLINKS_KS")
    });
    let has_forward_jump = lines.iter().any(|line| {
        line.starts_with("-A FORWARD ") && line.split_whitespace().last() == Some("QUANTLINKS_KS")
    });
    has_chain && has_drop && has_output_jump && has_forward_jump
}

/// Returns whether `pfctl -a quantlinks -sr` output contains the block-all rule.
fn pf_kill_switch_present(output: &str) -> bool {
    output
        .lines()
        .any(|line| line.trim_start().starts_with("block drop all"))
}

/// Monotonic per-process nonce for private pf rule directories.
#[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
static PF_RULES_SEQUENCE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes pf kill-switch rules into a freshly created owner-only directory.
///
/// # Errors
///
/// Returns [`DaemonError::Io`] when the private directory or rule file cannot
/// be created or written.
#[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
fn create_private_pf_rules(
    rules: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), DaemonError> {
    use core::hash::{BuildHasher, Hasher};
    use std::io::Write as _;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let base = std::env::temp_dir();
    let pid = std::process::id();
    let sequence = PF_RULES_SEQUENCE.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(sequence);
    let nonce = hasher.finish();
    let mut last_existing = false;
    for attempt in 0_u32..8 {
        let dir = base.join(format!("quantlinks-pf-{pid}-{nonce:x}-{attempt}"));
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        match builder.create(&dir) {
            Ok(()) => {
                let rules_path = dir.join("killswitch.conf");
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true).mode(0o600);
                let write_result = (|| -> std::io::Result<()> {
                    let mut file = options.open(&rules_path)?;
                    file.write_all(rules.as_bytes())?;
                    file.sync_all()
                })();
                if let Err(error) = write_result {
                    let _removed = std::fs::remove_dir_all(&dir);
                    return Err(DaemonError::Io(format!(
                        "cannot write private pf kill-switch rules: {error}"
                    )));
                }
                return Ok((dir, rules_path));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last_existing = true;
            }
            Err(error) => {
                return Err(DaemonError::Io(format!(
                    "cannot create private pf rules directory: {error}"
                )));
            }
        }
    }
    Err(DaemonError::Io(format!(
        "cannot allocate private pf rules directory (collision={last_existing})"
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

    /// Reads live firewall state from the host, or `None` when this backend
    /// cannot observe the host.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when the host query fails.
    fn observe_firewall(&mut self) -> Result<Option<bool>, DaemonError> {
        Ok(None)
    }

    /// Reads which of `routes` are currently installed on the host, or `None`
    /// when this backend cannot observe the host.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when the host query fails.
    fn observe_routes(&mut self, _routes: &[String]) -> Result<Option<Vec<String>>, DaemonError> {
        Ok(None)
    }

    /// Reads the live resolver mode from the host, or `None` when this backend
    /// cannot observe the host.
    ///
    /// # Errors
    ///
    /// Returns a typed daemon I/O error when the host query fails.
    fn observe_resolver(&mut self) -> Result<Option<DnsMode>, DaemonError> {
        Ok(None)
    }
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

    /// Runs one read-only host query through the injected runner.
    fn query(&mut self, program: &str, args: &[&str]) -> Result<Option<String>, DaemonError> {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        self.runner.query(program, &owned).map_err(DaemonError::Io)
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
            if enabled {
                let rules = "block drop all\npass quick on lo0 all\npass quick on utun all\n";
                let (rules_dir, rules_path) = create_private_pf_rules(rules)?;
                let path_text = rules_path.display().to_string();
                let result = self
                    .run("pfctl", &["-a", "quantlinks", "-f", &path_text])
                    .and_then(|()| self.run("pfctl", &["-E"]));
                let _removed_file = std::fs::remove_file(&rules_path);
                let _removed_dir = std::fs::remove_dir(&rules_dir);
                result?;
            } else {
                self.run_best_effort("pfctl", &["-a", "quantlinks", "-F", "rules"]);
                self.run_best_effort("pfctl", &["-d"]);
            }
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

    fn observe_firewall(&mut self) -> Result<Option<bool>, DaemonError> {
        let Some(os) = HostCommandOs::current() else {
            return Ok(None);
        };
        match os {
            HostCommandOs::Linux => {
                let Some(v4) = self.query("iptables", &["-S"])? else {
                    return Ok(None);
                };
                let Some(v6) = self.query("ip6tables", &["-S"])? else {
                    return Ok(None);
                };
                Ok(Some(
                    iptables_kill_switch_present(&v4) && iptables_kill_switch_present(&v6),
                ))
            }
            HostCommandOs::MacOs | HostCommandOs::Bsd => {
                let Some(output) = self.query("pfctl", &["-a", "quantlinks", "-sr"])? else {
                    return Ok(None);
                };
                Ok(Some(pf_kill_switch_present(&output)))
            }
            HostCommandOs::Windows => {
                let script = "$names=@('quantlinks-killswitch-allow-loopback','quantlinks-killswitch-allow-tunnel','quantlinks-killswitch'); if (@($names | Where-Object { Get-NetFirewallRule -DisplayName $_ -ErrorAction SilentlyContinue }).Count -eq 3) { 'enabled' } else { 'disabled' }";
                let Some(output) = self.query(
                    "powershell.exe",
                    &["-NoProfile", "-NonInteractive", "-Command", script],
                )?
                else {
                    return Ok(None);
                };
                Ok(Some(output.trim().eq_ignore_ascii_case("enabled")))
            }
        }
    }

    fn observe_routes(&mut self, routes: &[String]) -> Result<Option<Vec<String>>, DaemonError> {
        if routes.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let Some(os) = HostCommandOs::current() else {
            return Ok(None);
        };
        let observed_routes_output = match os {
            HostCommandOs::Linux => {
                let Some(v4) = self.query("ip", &["route", "show"])? else {
                    return Ok(None);
                };
                let Some(v6) = self.query("ip", &["-6", "route", "show"])? else {
                    return Ok(None);
                };
                Some(format!("{v4}\n{v6}"))
            }
            HostCommandOs::MacOs | HostCommandOs::Bsd => {
                let mut combined = String::new();
                if routes.iter().any(|route| route.contains('.')) {
                    let Some(v4) = self.query("netstat", &["-rn", "-f", "inet"])? else {
                        return Ok(None);
                    };
                    combined.push_str(&v4);
                    combined.push('\n');
                }
                if routes.iter().any(|route| route.contains(':')) {
                    let Some(v6) = self.query("netstat", &["-rn", "-f", "inet6"])? else {
                        return Ok(None);
                    };
                    combined.push_str(&v6);
                    combined.push('\n');
                }
                Some(combined)
            }
            HostCommandOs::Windows => self.query(
                "powershell.exe",
                &[
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Get-NetRoute -PolicyStore ActiveStore -ErrorAction SilentlyContinue | ForEach-Object { $_.DestinationPrefix }",
                ],
            )?,
        };
        let Some(output) = observed_routes_output else {
            return Ok(None);
        };
        let parser = if matches!(os, HostCommandOs::MacOs | HostCommandOs::Bsd) {
            netstat_destination_prefix
        } else {
            canonical_cidr_prefix
        };
        let present: Vec<String> = routes
            .iter()
            .filter(|route| route_line_matches(&output, route, parser))
            .cloned()
            .collect();
        Ok(Some(present))
    }

    fn observe_resolver(&mut self) -> Result<Option<DnsMode>, DaemonError> {
        self.resolver
            .observe_mode()
            .map_err(|error| DaemonError::Io(error.to_string()))
    }
}

/// Stateful production host-network implementation.
pub struct PlatformHostNetwork {
    /// Host programming operations.
    ops: RefCell<Box<dyn PlatformHostOps>>,
    /// Installed route prefixes.
    routes: BTreeSet<String>,
    /// Current resolver mode.
    resolver: DnsMode,
    /// Whether kill-switch firewall state is active.
    firewall_enabled: bool,
    /// Preferred VPN exit-node mesh endpoint from the last apply.
    exit_node: String,
    /// Active transfers (runtime hook state).
    active_transfers: usize,
    /// Active tunnel ids (runtime hook state).
    tunnels: BTreeSet<String>,
    /// Whether DHT/service announcements are active.
    announced: bool,
    /// Transmit queue depth (runtime hook state).
    transmit_queue_depth: usize,
    /// Whether host programming has been attempted in this process.
    programmed: bool,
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
            ops: RefCell::new(ops),
            routes: BTreeSet::new(),
            resolver: DnsMode::Disabled,
            firewall_enabled: false,
            exit_node: String::new(),
            active_transfers: 0,
            tunnels: BTreeSet::new(),
            announced: false,
            transmit_queue_depth: 0,
            programmed: false,
        }
    }

    /// Applies resolver mode if it differs from current state.
    fn set_resolver(&mut self, resolver: DnsMode) -> Result<(), DaemonError> {
        if self.resolver != resolver {
            self.ops.get_mut().apply_resolver(resolver)?;
            self.resolver = resolver;
        }
        Ok(())
    }

    /// Applies firewall mode if it differs from current state.
    fn set_firewall(&mut self, enabled: bool) -> Result<(), DaemonError> {
        if self.firewall_enabled != enabled {
            self.ops.get_mut().apply_firewall(enabled)?;
            self.firewall_enabled = enabled;
        }
        Ok(())
    }
}

impl HostNetwork for PlatformHostNetwork {
    fn apply_network_state(&mut self, intent: &NetworkIntent) -> Result<(), DaemonError> {
        self.programmed = true;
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
            self.ops.get_mut().remove_route(&route)?;
            let _removed = self.routes.remove(&route);
        }
        for route in added {
            self.ops.get_mut().add_route(&route)?;
            let _inserted = self.routes.insert(route);
        }
        self.set_resolver(intent.resolver)?;
        self.set_firewall(intent.firewall_enabled)?;
        self.exit_node.clone_from(&intent.exit_node);
        Ok(())
    }

    fn snapshot(&self) -> Result<HostNetworkSnapshot, DaemonError> {
        let (routes, resolver, firewall_enabled) = if self.programmed {
            let mut ops = self
                .ops
                .try_borrow_mut()
                .map_err(|_| DaemonError::Io(String::from("platform host operations are busy")))?;
            let managed_routes: Vec<String> = self.routes.iter().cloned().collect();
            let routes =
                ops.observe_routes(&managed_routes)?
                    .map_or(managed_routes, |mut observed| {
                        observed.sort_unstable();
                        observed.dedup();
                        observed
                    });
            let resolver = ops.observe_resolver()?.unwrap_or(self.resolver);
            let firewall_enabled = match ops.observe_firewall() {
                Ok(observed) => observed.unwrap_or(self.firewall_enabled),
                // When the kill switch is unarmed, an unprivileged daemon that
                // cannot query the host firewall (or lacks the tool) must not
                // fail ordinary config applies; armed state always fails closed.
                Err(error) if self.firewall_enabled => return Err(error),
                Err(_) => self.firewall_enabled,
            };
            (routes, resolver, firewall_enabled)
        } else {
            (
                self.routes.iter().cloned().collect(),
                self.resolver,
                self.firewall_enabled,
            )
        };
        Ok(HostNetworkSnapshot {
            routes,
            resolver,
            firewall_enabled,
            exit_node: self.exit_node.clone(),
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
                .get_mut()
                .remove_route(&route)
                .map_err(|error| error.to_string())?;
            let _removed = self.routes.remove(&route);
        }
        self.programmed = true;
        Ok(())
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        // Always ask the backend to restore/repair: a new daemon process has a
        // clean in-memory snapshot that cannot tell whether a crashed previous
        // process left an owned resolver file or NRPT rule behind.
        self.ops
            .get_mut()
            .apply_resolver(DnsMode::Disabled)
            .map_err(|error| error.to_string())?;
        self.resolver = DnsMode::Disabled;
        self.programmed = true;
        Ok(())
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        // Always issue the disable/cleanup path: a new daemon process cannot
        // trust its in-memory flag to know whether stale rules exist on the host.
        self.ops
            .get_mut()
            .apply_firewall(false)
            .map_err(|error| error.to_string())?;
        self.firewall_enabled = false;
        self.programmed = true;
        Ok(())
    }

    fn cleanup_orphan_host_state(&mut self, firewall_desired: bool) -> Result<(), DaemonError> {
        if !firewall_desired {
            self.ops.get_mut().apply_firewall(false)?;
            self.firewall_enabled = false;
        }
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        if self.transmit_queue_depth == 0 {
            return Ok(());
        }
        self.ops
            .get_mut()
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
            "0.0.0.0/0",
            "::/0",
            "1.2.3.4/0",
        ] {
            assert!(
                validate_route_prefix(invalid).is_err(),
                "invalid route accepted: {invalid:?}"
            );
            assert!(route_command(HostCommandOs::Windows, true, invalid).is_err());
        }
    }
}
