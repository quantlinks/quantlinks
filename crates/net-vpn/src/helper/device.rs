// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Devices behind the helper: the real host TUN and an in-memory stand-in.

use alloc::collections::VecDeque;
use alloc::sync::Arc;
use core::net::Ipv6Addr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use crate::VpnError;
use crate::group::{OVERLAY_PREFIX, Route, TUNNEL_MTU};
use crate::platform::{PlatformTun, TunDevice, TunPlatform};

/// A configured tunnel device.
pub trait Device: Send {
    /// Interface name.
    fn name(&self) -> &str;
    /// Reads one packet without blocking; zero means none is waiting.
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String>;
    /// Writes one packet to the host.
    fn write(&mut self, packet: &[u8]) -> Result<(), String>;
    /// Replaces the extra routes pointing into this device.
    fn set_routes(&mut self, routes: &[Route]) -> Result<(), String>;
}

/// Opens devices for the helper.
pub trait Backend: Send + Sync {
    /// Opens a device and assigns `address` inside its /64.
    fn open(&self, address: Ipv6Addr) -> Result<Box<dyn Device>, String>;
}

const MEMORY_QUEUE: usize = 512;

#[derive(Debug, Default)]
struct Queues {
    from_host: VecDeque<Vec<u8>>,
    to_host: VecDeque<Vec<u8>>,
    routes: Vec<Route>,
    closed: bool,
}

/// In-memory device whose host side stays reachable through clones.
#[derive(Debug, Clone)]
pub struct MemoryDevice {
    name: String,
    queues: Arc<Mutex<Queues>>,
}

impl MemoryDevice {
    /// Creates an open device.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            queues: Arc::default(),
        }
    }

    fn queues(&self) -> std::sync::MutexGuard<'_, Queues> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a packet as if the host had sent it.
    pub fn inject(&self, packet: Vec<u8>) -> Result<(), String> {
        let mut queues = self.queues();
        if queues.closed {
            return Err("device closed".into());
        }
        if queues.from_host.len() >= MEMORY_QUEUE {
            return Err("device queue is full".into());
        }
        queues.from_host.push_back(packet);
        Ok(())
    }

    /// Takes every packet delivered to the host.
    #[must_use]
    pub fn take(&self) -> Vec<Vec<u8>> {
        self.queues().to_host.drain(..).collect()
    }

    /// Routes currently pointing into the device.
    #[must_use]
    pub fn routes(&self) -> Vec<Route> {
        self.queues().routes.clone()
    }

    /// Marks the device closed.
    pub fn close(&self) {
        self.queues().closed = true;
    }
}

impl Device for MemoryDevice {
    fn name(&self) -> &str {
        &self.name
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        let mut queues = self.queues();
        if queues.closed {
            return Err("device closed".into());
        }
        let Some(packet) = queues.from_host.pop_front() else {
            return Ok(0);
        };
        let slot = buffer.get_mut(..packet.len()).ok_or("packet too large")?;
        slot.copy_from_slice(&packet);
        Ok(packet.len())
    }

    fn write(&mut self, packet: &[u8]) -> Result<(), String> {
        let mut queues = self.queues();
        if queues.closed {
            return Err("device closed".into());
        }
        if queues.to_host.len() >= MEMORY_QUEUE {
            queues.to_host.pop_front();
        }
        queues.to_host.push_back(packet.to_vec());
        Ok(())
    }

    fn set_routes(&mut self, routes: &[Route]) -> Result<(), String> {
        self.queues().routes = routes.to_vec();
        Ok(())
    }
}

/// Command dialect for configuring an interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// iproute2.
    Linux,
    /// ifconfig and route.
    MacOs,
    /// netsh.
    Windows,
}

/// One host command. Arguments come only from parsed addresses and the
/// kernel-assigned interface name.
pub type HostCommand = Vec<String>;

fn command(parts: &[&str]) -> HostCommand {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn prefix_of(address: Ipv6Addr) -> String {
    let mut octets = address.octets();
    octets[8..].fill(0);
    format!("{}/{OVERLAY_PREFIX}", Ipv6Addr::from(octets))
}

impl Dialect {
    /// Commands that assign `address` and bring the interface up.
    #[must_use]
    pub fn setup(self, name: &str, address: Ipv6Addr) -> Vec<HostCommand> {
        let mtu = TUNNEL_MTU.to_string();
        let host = address.to_string();
        let cidr = format!("{address}/{OVERLAY_PREFIX}");
        match self {
            Self::Linux => vec![
                command(&["ip", "link", "set", "dev", name, "mtu", &mtu, "up"]),
                command(&["ip", "-6", "addr", "add", &cidr, "dev", name, "nodad"]),
            ],
            Self::MacOs => vec![
                command(&[
                    "ifconfig",
                    name,
                    "inet6",
                    &host,
                    "prefixlen",
                    &OVERLAY_PREFIX.to_string(),
                    "alias",
                ]),
                command(&["ifconfig", name, "mtu", &mtu, "up"]),
                command(&[
                    "route",
                    "-n",
                    "add",
                    "-inet6",
                    &prefix_of(address),
                    "-interface",
                    name,
                ]),
            ],
            Self::Windows => vec![
                command(&[
                    "netsh",
                    "interface",
                    "ipv6",
                    "set",
                    "subinterface",
                    name,
                    &format!("mtu={mtu}"),
                    "store=active",
                ]),
                command(&[
                    "netsh",
                    "interface",
                    "ipv6",
                    "add",
                    "address",
                    name,
                    &cidr,
                    "store=active",
                ]),
            ],
        }
    }

    /// Command that adds or removes a route through the interface.
    #[must_use]
    pub fn route(self, name: &str, route: Route, add: bool) -> HostCommand {
        let route = route.to_string();
        match self {
            Self::Linux => command(&[
                "ip",
                "-6",
                "route",
                if add { "add" } else { "del" },
                &route,
                "dev",
                name,
            ]),
            Self::MacOs => command(&[
                "route",
                "-n",
                if add { "add" } else { "delete" },
                "-inet6",
                &route,
                "-interface",
                name,
            ]),
            Self::Windows => command(&[
                "netsh",
                "interface",
                "ipv6",
                if add { "add" } else { "delete" },
                "route",
                &route,
                name,
                "store=active",
            ]),
        }
    }
}

/// Resolves a tool from fixed system directories, never from `PATH`.
fn locate(tool: &str) -> Result<String, String> {
    let dirs: &[&str] = if cfg!(windows) {
        &[r"C:\Windows\System32"]
    } else {
        &["/sbin", "/usr/sbin", "/bin", "/usr/bin"]
    };
    let file = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_owned()
    };
    dirs.iter()
        .map(|dir| Path::new(dir).join(&file))
        .find(|path| path.is_file())
        .map(|path| path.display().to_string())
        .ok_or_else(|| format!("{tool} is not installed"))
}

fn run(command: &HostCommand) -> Result<(), String> {
    let (tool, args) = command.split_first().ok_or("empty command")?;
    let mut process = Command::new(locate(tool)?);
    if cfg!(unix) {
        process.env_clear();
    }
    let output = process
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{tool}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail: String = detail.trim().chars().take(200).collect();
        Err(format!("{tool} failed: {detail}"))
    }
}

/// Opens real host TUN devices. Requires privilege.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostBackend;

struct HostDevice {
    tun: PlatformTun,
    dialect: Dialect,
    routes: Vec<Route>,
}

impl Backend for HostBackend {
    fn open(&self, address: Ipv6Addr) -> Result<Box<dyn Device>, String> {
        let octets = address.octets();
        let tag: String = octets[1..6].iter().map(|b| format!("{b:02x}")).collect();
        let wanted = if cfg!(target_os = "macos") {
            "utun".to_owned()
        } else {
            format!("qlvpn{tag}")
        };
        let tun = PlatformTun::open(&wanted, TUNNEL_MTU).map_err(|e| e.to_string())?;
        let dialect = match tun.platform() {
            TunPlatform::LinuxTun => Dialect::Linux,
            TunPlatform::MacOsUtun => Dialect::MacOs,
            TunPlatform::WindowsWintun => Dialect::Windows,
            TunPlatform::Mock => return Err("unexpected mock device".into()),
        };
        let device = HostDevice {
            tun,
            dialect,
            routes: Vec::new(),
        };
        for step in dialect.setup(device.tun.name(), address) {
            run(&step)?;
        }
        Ok(Box::new(device))
    }
}

impl Device for HostDevice {
    fn name(&self) -> &str {
        self.tun.name()
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        match self.tun.read_packet(buffer) {
            Ok(len) => Ok(len),
            Err(VpnError::FrameTooLarge | VpnError::InvalidEncoding(_)) => Ok(0),
            Err(error) => Err(error.to_string()),
        }
    }

    fn write(&mut self, packet: &[u8]) -> Result<(), String> {
        self.tun
            .write_packet(packet)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn set_routes(&mut self, routes: &[Route]) -> Result<(), String> {
        let name = self.tun.name().to_owned();
        for old in self.routes.clone() {
            if !routes.contains(&old) {
                run(&self.dialect.route(&name, old, false))?;
                self.routes.retain(|route| *route != old);
            }
        }
        for new in routes {
            if !self.routes.contains(new) {
                run(&self.dialect.route(&name, *new, true))?;
                self.routes.push(*new);
            }
        }
        Ok(())
    }
}

impl Drop for HostDevice {
    fn drop(&mut self) {
        // Closing the descriptor removes the interface and its routes.
        drop(self.tun.close());
    }
}
