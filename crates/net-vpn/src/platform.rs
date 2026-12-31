// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Platform TUN abstraction, capabilities, macOS utun 4-byte header codec,
//! mock TUN device, and honest split-tunneling capability reporting.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "platform packet header offsets are fixed and bounded by explicit length checks"
)]

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::VpnError;

#[cfg(any(target_os = "linux", target_os = "macos"))]
/// Converts a byte to the platform `c_char` type without changing its bit pattern.
const fn c_char_from_byte(byte: u8) -> core::ffi::c_char {
    core::ffi::c_char::from_ne_bytes([byte])
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
/// Converts a platform `c_char` type to a byte without changing its bit pattern.
const fn byte_from_c_char(value: core::ffi::c_char) -> u8 {
    u8::from_ne_bytes(value.to_ne_bytes())
}

/// Parses a macOS `utunN` name into the kernel `sc_unit` value (`N + 1`).
///
/// # Errors
///
/// Returns [`VpnError::InvalidConfig`] when the name is not `utun` plus digits.
pub fn macos_utun_sc_unit(name: &str) -> Result<u32, VpnError> {
    let digits = name
        .strip_prefix("utun")
        .ok_or(VpnError::InvalidConfig("TUN name must be utunN"))?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(VpnError::InvalidConfig("TUN name must be utunN"));
    }
    let unit = digits
        .parse::<u32>()
        .map_err(|_| VpnError::InvalidConfig("TUN name must be utunN"))?;
    unit.checked_add(1)
        .ok_or(VpnError::InvalidConfig("TUN unit overflow"))
}

/// Detected host platform.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformOs {
    /// Linux.
    Linux,
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
    /// Other/unknown.
    Other,
}

/// Platform tier for per-application split tunneling.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitTunnelTier {
    /// Linux policy routing.
    LinuxPolicyRouting,
    /// macOS Network Extension system extension entitlement.
    MacOsNetworkExtensionEntitlement,
    /// Windows Filtering Platform callout.
    WindowsWfpCallout,
    /// Unavailable on this platform/build.
    Unavailable,
}

impl SplitTunnelTier {
    /// Returns a stable diagnostic name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LinuxPolicyRouting => "linux-policy-routing",
            Self::MacOsNetworkExtensionEntitlement => "macos-network-extension-entitlement",
            Self::WindowsWfpCallout => "windows-wfp-callout",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Split-tunneling capability report (honest about unavailability).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitTunnelCapability {
    /// Platform tier.
    pub tier: SplitTunnelTier,
    /// Whether split tunneling is actually available in this build/host.
    pub available: bool,
    /// Honest reason/detail.
    pub reason: &'static str,
}

/// Platform capability report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    /// Host OS.
    pub os: PlatformOs,
    /// Whether TUN creation requires elevated privileges/`CAP_NET_ADMIN`.
    pub tun_requires_privilege: bool,
    /// macOS utun packet header bytes to strip/add (0 elsewhere).
    pub macos_utun_header_bytes: u8,
    /// Whether Wintun is embedded in this Windows build.
    pub wintun_embedded: bool,
    /// Split-tunneling capability tier/report.
    pub split_tunnel: SplitTunnelCapability,
}

impl PlatformCapabilities {
    /// Detects compile-time/host platform capabilities.
    #[must_use]
    pub const fn detect() -> Self {
        #[cfg(target_os = "linux")]
        {
            Self {
                os: PlatformOs::Linux,
                tun_requires_privilege: true,
                macos_utun_header_bytes: 0,
                wintun_embedded: false,
                split_tunnel: SplitTunnelCapability {
                    tier: SplitTunnelTier::LinuxPolicyRouting,
                    available: cfg!(feature = "split-tunnel"),
                    reason: if cfg!(feature = "split-tunnel") {
                        "Linux policy-routing split tunneling enabled"
                    } else {
                        "split-tunnel feature not enabled; reports unavailable"
                    },
                },
            }
        }
        #[cfg(target_os = "macos")]
        {
            Self {
                os: PlatformOs::MacOs,
                tun_requires_privilege: true,
                macos_utun_header_bytes: 4,
                wintun_embedded: false,
                split_tunnel: SplitTunnelCapability {
                    tier: SplitTunnelTier::MacOsNetworkExtensionEntitlement,
                    available: false,
                    reason: "requires Network Extension system extension entitlement and notarization",
                },
            }
        }
        #[cfg(target_os = "windows")]
        {
            Self {
                os: PlatformOs::Windows,
                tun_requires_privilege: true,
                macos_utun_header_bytes: 0,
                wintun_embedded: cfg!(feature = "wintun-embed"),
                split_tunnel: SplitTunnelCapability {
                    tier: SplitTunnelTier::WindowsWfpCallout,
                    available: false,
                    reason: "requires signed Windows Filtering Platform callout driver",
                },
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            Self {
                os: PlatformOs::Other,
                tun_requires_privilege: true,
                macos_utun_header_bytes: 0,
                wintun_embedded: false,
                split_tunnel: SplitTunnelCapability {
                    tier: SplitTunnelTier::Unavailable,
                    available: false,
                    reason: "platform split-tunneling tier unavailable",
                },
            }
        }
    }
}

/// TUN implementation kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunPlatform {
    /// Linux tunN.
    LinuxTun,
    /// macOS utunN (4-byte family header).
    MacOsUtun,
    /// Windows Wintun.
    WindowsWintun,
    /// Deterministic mock device.
    Mock,
}

/// Layer 3 TUN device abstraction.
pub trait TunDevice {
    /// Interface name.
    fn name(&self) -> &str;

    /// Configured MTU.
    fn mtu(&self) -> usize;

    /// Platform kind.
    fn platform(&self) -> TunPlatform;

    /// Reads one IP packet into `buf`, returning bytes read. Reads never
    /// block: zero means no packet is waiting.
    ///
    /// # Errors
    ///
    /// Returns platform/encoding errors.
    fn read_packet(&mut self, buf: &mut [u8]) -> Result<usize, VpnError>;

    /// Writes one IP packet. Zero means the device was busy and dropped it.
    ///
    /// # Errors
    ///
    /// Returns platform/encoding errors.
    fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError>;

    /// Closes the device.
    ///
    /// # Errors
    ///
    /// Returns platform errors.
    fn close(&mut self) -> Result<(), VpnError>;
}

/// macOS utun 4-byte protocol-family header codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MacOsUtunCodec;

/// `AF_INET` family value in macOS utun headers.
pub const MACOS_AF_INET: u32 = 2;
/// `AF_INET6` family value in macOS utun headers.
pub const MACOS_AF_INET6: u32 = 30;

impl MacOsUtunCodec {
    /// Strips the 4-byte utun header and validates the protocol family.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidEncoding`] for short frames or unknown family.
    pub fn strip_header(packet: &[u8]) -> Result<&[u8], VpnError> {
        validate_utun_header(packet)?;
        packet
            .get(4..)
            .ok_or(VpnError::InvalidEncoding("utun payload missing"))
    }

    /// Returns the 4-byte utun family header bytes for `packet`.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidEncoding`] for empty/unknown IP version packets.
    fn header_bytes(packet: &[u8]) -> Result<[u8; 4], VpnError> {
        let first = *packet
            .first()
            .ok_or(VpnError::InvalidEncoding("empty IP packet"))?;
        let family = match first >> 4 {
            4 => MACOS_AF_INET,
            6 => MACOS_AF_INET6,
            _ => return Err(VpnError::InvalidEncoding("unknown IP version")),
        };
        Ok(family.to_be_bytes())
    }

    /// Adds a 4-byte utun family header based on the IP version nibble.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::InvalidEncoding`] for empty/unknown IP version packets.
    pub fn add_header(packet: &[u8]) -> Result<Vec<u8>, VpnError> {
        let header = Self::header_bytes(packet)?;
        let mut out = Vec::with_capacity(packet.len().saturating_add(4));
        out.extend_from_slice(&header);
        out.extend_from_slice(packet);
        Ok(out)
    }
}

/// Validates that `packet` starts with a supported 4-byte utun family header.
fn validate_utun_header(packet: &[u8]) -> Result<(), VpnError> {
    if packet.len() < 4 {
        return Err(VpnError::InvalidEncoding("utun packet shorter than header"));
    }
    let family_bytes = packet
        .get(..4)
        .ok_or(VpnError::InvalidEncoding("utun header missing"))?;
    let family = u32::from_be_bytes(
        family_bytes
            .try_into()
            .map_err(|_| VpnError::InvalidEncoding("utun header length mismatch"))?,
    );
    if family != MACOS_AF_INET && family != MACOS_AF_INET6 {
        return Err(VpnError::InvalidEncoding("unsupported utun family"));
    }
    Ok(())
}

/// Deterministic in-memory mock TUN device for tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockTun {
    /// Interface name.
    name: String,
    /// MTU.
    mtu: usize,
    /// Packets available to read.
    inbound: VecDeque<Vec<u8>>,
    /// Packets written by the stack.
    written: Vec<Vec<u8>>,
    /// Whether the device is open.
    open: bool,
}

impl MockTun {
    /// Creates a mock TUN device.
    ///
    /// # Errors
    ///
    /// Returns config error for zero MTU.
    pub fn new(name: impl Into<String>, mtu: usize) -> Result<Self, VpnError> {
        if mtu == 0 {
            return Err(VpnError::InvalidConfig("TUN MTU must be non-zero"));
        }
        Ok(Self {
            name: name.into(),
            mtu,
            inbound: VecDeque::new(),
            written: Vec::new(),
            open: true,
        })
    }

    /// Injects an inbound packet for the next read.
    pub fn inject_inbound(&mut self, packet: Vec<u8>) {
        self.inbound.push_back(packet);
    }

    /// Returns packets written through the mock device.
    #[must_use]
    pub fn written_packets(&self) -> &[Vec<u8>] {
        &self.written
    }

    /// Returns whether the device is open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }
}

impl TunDevice for MockTun {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtu(&self) -> usize {
        self.mtu
    }

    fn platform(&self) -> TunPlatform {
        TunPlatform::Mock
    }

    fn read_packet(&mut self, buf: &mut [u8]) -> Result<usize, VpnError> {
        if !self.open {
            return Err(VpnError::PlatformUnavailable("mock TUN closed"));
        }
        let Some(packet) = self.inbound.pop_front() else {
            return Ok(0);
        };
        if packet.len() > buf.len() {
            return Err(VpnError::FrameTooLarge);
        }
        if let Some(slot) = buf.get_mut(..packet.len()) {
            slot.copy_from_slice(&packet);
        }
        Ok(packet.len())
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError> {
        if !self.open {
            return Err(VpnError::PlatformUnavailable("mock TUN closed"));
        }
        if packet.len() > self.mtu {
            return Err(VpnError::FrameTooLarge);
        }
        self.written.push(packet.to_vec());
        Ok(packet.len())
    }

    fn close(&mut self) -> Result<(), VpnError> {
        self.open = false;
        Ok(())
    }
}

/// Platform TUN device backed by the OS where available.
#[cfg(unix)]
#[derive(Debug)]
pub struct PlatformTun {
    /// File descriptor for the TUN device.
    fd: libc::c_int,
    /// Interface name.
    name: String,
    /// Configured MTU.
    mtu: usize,
    /// Platform kind.
    platform: TunPlatform,
}

/// Platform TUN device backed by the OS where available.
#[cfg(not(unix))]
#[derive(Debug)]
pub struct PlatformTun {
    /// Interface name.
    pub(crate) name: String,
    /// Configured MTU.
    pub(crate) mtu: usize,
    /// Platform kind.
    pub(crate) platform: TunPlatform,
    /// Wintun adapter/ring session on Windows when the feature is enabled.
    #[cfg(all(windows, feature = "wintun-embed"))]
    pub(crate) wintun: Option<crate::wintun::WintunSession>,
}

#[cfg(target_os = "linux")]
mod linux_tun {
    //! Linux `/dev/net/tun` creation and ioctl wrappers.

    use alloc::string::String;
    use alloc::vec::Vec;
    use core::ffi::c_char;

    use super::{byte_from_c_char, c_char_from_byte};
    use crate::error::VpnError;
    use crate::platform::{PlatformTun, TunPlatform};

    /// Linux `TUNSETIFF` ioctl number.
    const TUNSETIFF: libc::c_ulong = 0x4004_54ca;
    /// `IFF_TUN` flag.
    const IFF_TUN: libc::c_short = 0x0001;
    /// `IFF_NO_PI` flag.
    const IFF_NO_PI: libc::c_short = 0x1000;
    /// Interface name buffer length.
    const IFNAMSIZ: usize = 16;

    /// Linux `ifreq` layout for `TUNSETIFF`.
    #[repr(C)]
    struct IfReq {
        /// Interface name.
        name: [c_char; IFNAMSIZ],
        /// Flags.
        flags: libc::c_short,
        /// Padding to match `struct ifreq` size.
        padding: [u8; 22],
    }

    /// Opens a Linux `tunN` device.
    pub(super) fn open(name: &str, mtu: usize) -> Result<PlatformTun, VpnError> {
        let path = b"/dev/net/tun\0";
        // SAFETY: `path` is a valid NUL-terminated C string for the duration
        // of the `open` call, and `open` does not retain the pointer.
        let raw_fd = unsafe {
            libc::open(
                path.as_ptr().cast::<c_char>(),
                libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if raw_fd < 0 {
            return Err(map_errno());
        }
        let mut request = IfReq {
            name: [0; IFNAMSIZ],
            flags: IFF_TUN | IFF_NO_PI,
            padding: [0; 22],
        };
        for (slot, byte) in request.name.iter_mut().zip(
            name.as_bytes()
                .iter()
                .copied()
                .take(IFNAMSIZ.saturating_sub(1)),
        ) {
            *slot = c_char_from_byte(byte);
        }
        // SAFETY: `raw_fd` is a valid open TUN file descriptor and `request`
        // points to a properly aligned `ifreq`-sized buffer for TUNSETIFF.
        let result = unsafe { libc::ioctl(raw_fd, TUNSETIFF, &mut request) };
        if result < 0 {
            let error = map_errno();
            // SAFETY: `raw_fd` was opened above and is not used after close.
            let _closed = unsafe { libc::close(raw_fd) };
            return Err(error);
        }
        let name_bytes: Vec<u8> = request
            .name
            .iter()
            .take_while(|byte| **byte != 0)
            .map(|byte| byte_from_c_char(*byte))
            .collect();
        let actual_name = String::from_utf8_lossy(&name_bytes).into_owned();
        Ok(PlatformTun {
            fd: raw_fd,
            name: actual_name,
            mtu,
            platform: TunPlatform::LinuxTun,
        })
    }

    /// Maps the last OS error to a typed VPN error.
    pub(super) fn map_errno() -> VpnError {
        let errno = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO);
        if errno == libc::EACCES || errno == libc::EPERM {
            VpnError::PrivilegeRequired
        } else if errno == libc::ENOENT || errno == libc::ENODEV || errno == libc::ENOTTY {
            VpnError::PlatformUnavailable("Linux TUN device not available")
        } else {
            VpnError::PlatformUnavailable("Linux TUN open failed")
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_tun {
    //! macOS utun creation via `com.apple.net.utun_control`.

    use alloc::string::String;
    use core::ffi::c_char;

    use super::{byte_from_c_char, c_char_from_byte};
    use crate::error::VpnError;
    use crate::platform::{PlatformTun, TunPlatform};

    /// `PF_SYSTEM` address family.
    const PF_SYSTEM: libc::c_int = 32;
    /// `SYSPROTO_CONTROL` socket protocol.
    const SYSPROTO_CONTROL: libc::c_int = 2;
    /// `CTLIOCGINFO` ioctl number.
    const CTLIOCGINFO: libc::c_ulong = 0xc064_4e03;
    /// utun control name.
    const UTUN_CONTROL_NAME: &[u8] = b"com.apple.net.utun_control";

    /// `ctl_info` payload for `CTLIOCGINFO`.
    #[repr(C)]
    struct CtlInfo {
        /// Control id returned by ioctl.
        ctl_id: u32,
        /// Control name.
        ctl_name: [c_char; 96],
    }

    /// `sockaddr_ctl` payload for utun connect.
    #[repr(C)]
    struct SockaddrCtl {
        /// Length.
        sc_len: u8,
        /// Family.
        sc_family: u8,
        /// System address.
        ss_sysaddr: u16,
        /// Control id.
        sc_id: u32,
        /// Unit.
        sc_unit: u32,
        /// Reserved.
        sc_reserved: [u32; 5],
    }

    /// Opens a macOS `utunN` device.
    pub(super) fn open(name: &str, mtu: usize) -> Result<PlatformTun, VpnError> {
        // SAFETY: `socket` is called with valid constants and returns a new fd.
        let fd = unsafe { libc::socket(PF_SYSTEM, libc::SOCK_DGRAM, SYSPROTO_CONTROL) };
        if fd < 0 {
            return Err(map_errno());
        }
        let mut info = CtlInfo {
            ctl_id: 0,
            ctl_name: [0; 96],
        };
        for (slot, byte) in info
            .ctl_name
            .iter_mut()
            .zip(UTUN_CONTROL_NAME.iter().copied())
        {
            *slot = c_char_from_byte(byte);
        }
        // SAFETY: `fd` is a valid control socket and `info` is a properly
        // aligned ctl_info buffer valid for the ioctl duration.
        let result = unsafe { libc::ioctl(fd, CTLIOCGINFO, &mut info) };
        if result < 0 {
            let error = map_errno();
            // SAFETY: `fd` was created above and is not used after close.
            let _closed = unsafe { libc::close(fd) };
            return Err(error);
        }
        // The bare name `utun` lets the kernel pick a free unit.
        let requested_unit = if name == "utun" {
            Ok(0)
        } else {
            crate::platform::macos_utun_sc_unit(name)
        };
        let sc_unit = match requested_unit {
            Ok(unit) => unit,
            Err(error) => {
                // SAFETY: `fd` was created above and is not used after close.
                let _closed = unsafe { libc::close(fd) };
                return Err(error);
            }
        };
        let address = SockaddrCtl {
            sc_len: u8::try_from(size_of::<SockaddrCtl>()).unwrap_or(0),
            sc_family: u8::try_from(PF_SYSTEM).unwrap_or(0),
            ss_sysaddr: 2,
            sc_id: info.ctl_id,
            sc_unit,
            sc_reserved: [0; 5],
        };
        // SAFETY: `fd` is a valid socket and `address` is a valid sockaddr_ctl
        // with length covering its initialized fields.
        let connect_result = unsafe {
            libc::connect(
                fd,
                core::ptr::from_ref(&address).cast::<libc::sockaddr>(),
                libc::socklen_t::try_from(size_of::<SockaddrCtl>()).unwrap_or(0),
            )
        };
        if connect_result < 0 {
            let error = map_errno();
            // SAFETY: `fd` was created above and is not used after close.
            let _closed = unsafe { libc::close(fd) };
            return Err(error);
        }
        let mut ifname: [c_char; 16] = [0; 16];
        let mut ifname_len =
            libc::socklen_t::try_from(ifname.len()).unwrap_or(libc::socklen_t::MAX);
        // SAFETY: `fd` is a connected utun control socket and `ifname` is a
        // writable IFNAMSIZ-sized buffer whose length is passed by pointer.
        let name_result = unsafe {
            libc::getsockopt(
                fd,
                SYSPROTO_CONTROL,
                libc::UTUN_OPT_IFNAME,
                ifname.as_mut_ptr().cast(),
                &raw mut ifname_len,
            )
        };
        if name_result < 0 {
            let error = map_errno();
            // SAFETY: `fd` was created above and is not used after close.
            let _closed = unsafe { libc::close(fd) };
            return Err(error);
        }
        let actual_name = ifname
            .iter()
            .take_while(|byte| **byte != 0)
            .map(|byte| char::from(byte_from_c_char(*byte)))
            .collect::<String>();
        if actual_name.is_empty() {
            // SAFETY: `fd` was created above and is not used after close.
            let _closed = unsafe { libc::close(fd) };
            return Err(VpnError::PlatformUnavailable(
                "macOS utun interface name unavailable",
            ));
        }
        // SAFETY: `fd` is a connected utun socket owned by this function.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        // SAFETY: `fd` is still owned here and the flags are valid.
        let nonblocking = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
        // SAFETY: `fd` is still owned here and the flag is valid.
        let cloexec = unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
        if flags < 0 || nonblocking < 0 || cloexec < 0 {
            // SAFETY: `fd` was created above and is not used after close.
            let _closed = unsafe { libc::close(fd) };
            return Err(VpnError::PlatformUnavailable(
                "macOS utun cannot be made non-blocking",
            ));
        }
        Ok(PlatformTun {
            fd,
            name: actual_name,
            mtu,
            platform: TunPlatform::MacOsUtun,
        })
    }

    /// Maps the last OS error to a typed VPN error.
    pub(super) fn map_errno() -> VpnError {
        let errno = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO);
        if errno == libc::EACCES || errno == libc::EPERM {
            VpnError::PrivilegeRequired
        } else {
            VpnError::PlatformUnavailable("macOS utun unavailable")
        }
    }
}

impl PlatformTun {
    /// Opens the platform Layer 3 TUN device.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::PrivilegeRequired`] when privileges are missing or
    /// [`VpnError::PlatformUnavailable`] when the platform TUN is unavailable.
    pub fn open(name: &str, mtu: usize) -> Result<Self, VpnError> {
        if mtu == 0 {
            return Err(VpnError::InvalidConfig("TUN MTU must be non-zero"));
        }
        if name.trim().is_empty() {
            return Err(VpnError::InvalidConfig("TUN name must be non-empty"));
        }
        #[cfg(target_os = "linux")]
        {
            linux_tun::open(name, mtu)
        }
        #[cfg(target_os = "macos")]
        {
            macos_tun::open(name, mtu)
        }
        #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
        {
            Err(VpnError::PlatformUnavailable(
                "platform TUN backend not implemented",
            ))
        }
        #[cfg(all(windows, feature = "wintun-embed"))]
        {
            crate::wintun::open(name, mtu)
        }
        #[cfg(all(windows, not(feature = "wintun-embed")))]
        {
            Err(VpnError::PlatformUnavailable(
                "Wintun embedding requires the wintun-embed platform feature",
            ))
        }
        #[cfg(all(not(unix), not(windows)))]
        {
            Err(VpnError::PlatformUnavailable(
                "platform TUN backend not implemented",
            ))
        }
    }
}

/// Whether the last I/O call on a non-blocking descriptor should be retried.
#[cfg(unix)]
fn would_block() -> bool {
    matches!(
        std::io::Error::last_os_error().kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
    )
}

#[cfg(unix)]
impl TunDevice for PlatformTun {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtu(&self) -> usize {
        self.mtu
    }

    fn platform(&self) -> TunPlatform {
        self.platform
    }

    fn read_packet(&mut self, buf: &mut [u8]) -> Result<usize, VpnError> {
        if self.fd < 0 {
            return Err(VpnError::PlatformUnavailable("TUN closed"));
        }
        // SAFETY: `self.fd` is a valid open descriptor and `buf` is a valid
        // writable buffer for its full length.
        let read = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
        if read < 0 {
            return if would_block() {
                Ok(0)
            } else {
                Err(VpnError::PlatformUnavailable("TUN read failed"))
            };
        }
        let read_len = usize::try_from(read)
            .map_err(|_| VpnError::PlatformUnavailable("TUN read length overflow"))?;
        #[cfg(target_os = "macos")]
        {
            if read_len == 0 {
                return Ok(0);
            }
            let _payload_check = MacOsUtunCodec::strip_header(&buf[..read_len])?;
            let payload_len = read_len.saturating_sub(4);
            buf.copy_within(4..read_len, 0);
            Ok(payload_len)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Ok(read_len)
        }
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError> {
        if self.fd < 0 {
            return Err(VpnError::PlatformUnavailable("TUN closed"));
        }
        if packet.len() > self.mtu {
            return Err(VpnError::FrameTooLarge);
        }
        #[cfg(target_os = "macos")]
        {
            let header = MacOsUtunCodec::header_bytes(packet)?;
            let iovecs = [
                libc::iovec {
                    iov_base: header.as_ptr().cast_mut().cast(),
                    iov_len: header.len(),
                },
                libc::iovec {
                    iov_base: packet.as_ptr().cast_mut().cast(),
                    iov_len: packet.len(),
                },
            ];
            // SAFETY: `self.fd` is a valid open descriptor and both iovecs point
            // to readable buffers for the duration of the `writev` call.
            let written = unsafe {
                libc::writev(
                    self.fd,
                    iovecs.as_ptr(),
                    libc::c_int::try_from(iovecs.len()).unwrap_or(0),
                )
            };
            if written < 0 {
                return if would_block() {
                    Ok(0)
                } else {
                    Err(VpnError::PlatformUnavailable("TUN write failed"))
                };
            }
            Ok(packet.len())
        }
        #[cfg(not(target_os = "macos"))]
        {
            // SAFETY: `self.fd` is a valid open descriptor and `packet` is a
            // valid readable buffer for its full length.
            let written = unsafe { libc::write(self.fd, packet.as_ptr().cast(), packet.len()) };
            if written < 0 {
                return if would_block() {
                    Ok(0)
                } else {
                    Err(VpnError::PlatformUnavailable("TUN write failed"))
                };
            }
            Ok(packet.len())
        }
    }

    fn close(&mut self) -> Result<(), VpnError> {
        if self.fd >= 0 {
            // SAFETY: `self.fd` is an owned valid descriptor; closing once is
            // safe and we mark it closed immediately afterwards.
            let result = unsafe { libc::close(self.fd) };
            self.fd = -1;
            if result < 0 {
                return Err(VpnError::PlatformUnavailable("TUN close failed"));
            }
        }
        Ok(())
    }
}

#[cfg(all(windows, feature = "wintun-embed"))]
impl TunDevice for PlatformTun {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtu(&self) -> usize {
        self.mtu
    }

    fn platform(&self) -> TunPlatform {
        self.platform
    }

    fn read_packet(&mut self, buf: &mut [u8]) -> Result<usize, VpnError> {
        crate::wintun::read_packet(self, buf)
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<usize, VpnError> {
        crate::wintun::write_packet(self, packet)
    }

    fn close(&mut self) -> Result<(), VpnError> {
        crate::wintun::close(self);
        Ok(())
    }
}

#[cfg(all(not(unix), not(all(windows, feature = "wintun-embed"))))]
impl TunDevice for PlatformTun {
    fn name(&self) -> &str {
        &self.name
    }

    fn mtu(&self) -> usize {
        self.mtu
    }

    fn platform(&self) -> TunPlatform {
        self.platform
    }

    fn read_packet(&mut self, _buf: &mut [u8]) -> Result<usize, VpnError> {
        Err(VpnError::PlatformUnavailable("platform TUN not opened"))
    }

    fn write_packet(&mut self, _packet: &[u8]) -> Result<usize, VpnError> {
        Err(VpnError::PlatformUnavailable("platform TUN not opened"))
    }

    fn close(&mut self) -> Result<(), VpnError> {
        Ok(())
    }
}

#[cfg(unix)]
impl Drop for PlatformTun {
    fn drop(&mut self) {
        if self.fd >= 0 {
            // SAFETY: `self.fd` is an owned valid descriptor; close on drop is
            // idempotent after `close` marks the fd closed.
            let _closed = unsafe { libc::close(self.fd) };
            self.fd = -1;
        }
    }
}

/// Returns the platform capability report for diagnostics.
#[must_use]
pub const fn platform_capabilities() -> PlatformCapabilities {
    PlatformCapabilities::detect()
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod c_char_conversion_tests {
    //! Round-trip tests for portable `c_char` byte conversions.
    use super::{byte_from_c_char, c_char_from_byte};

    /// Each byte keeps its value across `u8`/`c_char` conversions.
    #[test]
    fn all_bytes_roundtrip() {
        for byte in 0..=u8::MAX {
            assert_eq!(byte_from_c_char(c_char_from_byte(byte)), byte);
        }
    }
}
