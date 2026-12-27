// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Platform offload capability detection and graceful fallback planning.

/// Maximum UDP GSO segments coalesced by Linux (`UDP_MAX_SEGMENTS`).
pub const MAX_GSO_SEGMENTS: usize = 64;
/// Linux kernel minor version that introduced UDP GSO.
pub const LINUX_UDP_GSO_MINOR: u32 = 18;
/// Linux kernel major version of [`LINUX_UDP_GSO_MINOR`].
pub const LINUX_UDP_GSO_MAJOR: u32 = 4;
/// Linux kernel version that introduced `io_uring`.
pub const LINUX_IO_URING_MAJOR: u32 = 5;
/// Linux kernel minor version that introduced `io_uring`.
pub const LINUX_IO_URING_MINOR: u32 = 6;

/// Capabilities detected or reported by a platform UDP driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OffloadCapabilities {
    /// UDP segmentation offload (`UDP_SEGMENT`) on send.
    pub gso: bool,
    /// UDP receive coalescing (`UDP_GRO`) on receive.
    pub gro: bool,
    /// Batched send path (`sendmmsg`).
    pub sendmmsg: bool,
    /// Batched receive path (`recvmmsg`).
    pub recvmmsg: bool,
    /// Windows UDP send segmentation offload (disabled by policy).
    pub uso: bool,
    /// Windows UDP receive coalescing (disabled by policy).
    pub uro: bool,
    /// Optional compio `io_uring` completion worker support.
    pub io_uring: bool,
    /// Windows I/O completion port transport support.
    pub iocp: bool,
}

impl OffloadCapabilities {
    /// No offload or batching capability; conservative per-packet fallback.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            gso: false,
            gro: false,
            sendmmsg: false,
            recvmmsg: false,
            uso: false,
            uro: false,
            io_uring: false,
            iocp: false,
        }
    }
}

/// High-level request for offload and batching features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffloadRequest {
    /// Request Linux GSO coalescing on send.
    pub gso: bool,
    /// Request Linux GRO coalescing on receive.
    pub gro: bool,
    /// Request `sendmmsg`/`recvmmsg` batching where available.
    pub batch: bool,
    /// Request the optional compio `io_uring` completion worker.
    pub io_uring: bool,
    /// Request Windows IOCP mode.
    pub iocp: bool,
}

impl OffloadRequest {
    /// Requests every supported offload; unsupported pieces fall back.
    #[must_use]
    pub const fn all() -> Self {
        Self {
            gso: true,
            gro: true,
            batch: true,
            io_uring: true,
            iocp: true,
        }
    }

    /// Conservative per-packet fallback request.
    #[must_use]
    pub const fn conservative() -> Self {
        Self {
            gso: false,
            gro: false,
            batch: false,
            io_uring: false,
            iocp: false,
        }
    }
}

/// Effective offload plan after intersecting a request with platform support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffloadPlan {
    /// Effective send GSO decision.
    pub gso: bool,
    /// Effective receive GRO decision.
    pub gro: bool,
    /// Effective batched send decision.
    pub sendmmsg: bool,
    /// Effective batched receive decision.
    pub recvmmsg: bool,
    /// Effective compio `io_uring` decision.
    pub io_uring: bool,
    /// Effective Windows IOCP decision.
    pub iocp: bool,
    /// Whether any requested capability was downgraded.
    pub fell_back: bool,
}

impl OffloadPlan {
    /// Resolves requested features against detected capabilities.
    #[must_use]
    pub const fn resolve(request: OffloadRequest, caps: OffloadCapabilities) -> Self {
        let gso = request.gso && caps.gso;
        let gro = request.gro && caps.gro;
        let sendmmsg = request.batch && caps.sendmmsg;
        let recvmmsg = request.batch && caps.recvmmsg;
        let io_uring = request.io_uring && caps.io_uring;
        let iocp = request.iocp && caps.iocp;
        let fell_back = (request.gso && !caps.gso)
            || (request.gro && !caps.gro)
            || (request.batch && !(caps.sendmmsg && caps.recvmmsg))
            || (request.io_uring && !caps.io_uring)
            || (request.iocp && !caps.iocp);
        Self {
            gso,
            gro,
            sendmmsg,
            recvmmsg,
            io_uring,
            iocp,
            fell_back,
        }
    }
}

/// Parses a Linux `uname -r` style release into `(major, minor)`.
///
/// Returns `None` for malformed releases rather than guessing a version.
#[must_use]
pub fn parse_kernel_major_minor(release: &str) -> Option<(u32, u32)> {
    let mut parts = release.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor_text = parts.next()?;
    let digits: String = minor_text
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let minor = digits.parse::<u32>().ok()?;
    Some((major, minor))
}

/// Returns whether a Linux kernel version supports UDP GSO (>= 4.18).
#[must_use]
pub const fn supports_udp_gso(major: u32, minor: u32) -> bool {
    major > LINUX_UDP_GSO_MAJOR || (major == LINUX_UDP_GSO_MAJOR && minor >= LINUX_UDP_GSO_MINOR)
}

/// Returns whether a Linux kernel version supports `io_uring` (>= 5.6).
#[must_use]
pub const fn supports_io_uring(major: u32, minor: u32) -> bool {
    major > LINUX_IO_URING_MAJOR || (major == LINUX_IO_URING_MAJOR && minor >= LINUX_IO_URING_MINOR)
}
