//! Typed errors for VPN platform, transport, authorization, and policy.

use core::fmt;

/// Error returned by `net-vpn`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VpnError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed encoding or packet.
    InvalidEncoding(&'static str),
    /// Workload/envelope policy refusal (for example E0 TUN).
    PolicyRejected(&'static str),
    /// Packet exceeds clamped VPN MTU.
    FrameTooLarge,
    /// Platform TUN is unavailable or requires privileges.
    PlatformUnavailable(&'static str),
    /// Privileged operation was denied or not available in this environment.
    PrivilegeRequired,
    /// Prefix UCAN authorization rejected.
    PrefixUnauthorized(&'static str),
    /// Revocation gossip/list rejected.
    RevocationRejected(&'static str),
    /// Route isolation/kill switch/leak policy failure.
    RoutePolicy(&'static str),
    /// State journal failure.
    Journal(&'static str),
    /// Pacing or congestion hook rejected the datagram.
    TransportRefused(&'static str),
    /// Platform route configuration unsupported.
    RouteConfigUnsupported(&'static str),
}

impl fmt::Display for VpnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid VPN config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid VPN encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "VPN policy rejected: {reason}"),
            Self::FrameTooLarge => f.write_str("VPN frame exceeds clamped MTU"),
            Self::PlatformUnavailable(reason) => write!(f, "platform TUN unavailable: {reason}"),
            Self::PrivilegeRequired => f.write_str("privileged TUN operation required"),
            Self::PrefixUnauthorized(reason) => write!(f, "prefix UCAN unauthorized: {reason}"),
            Self::RevocationRejected(reason) => write!(f, "revocation rejected: {reason}"),
            Self::RoutePolicy(reason) => write!(f, "VPN route policy rejected: {reason}"),
            Self::Journal(reason) => write!(f, "VPN state journal error: {reason}"),
            Self::TransportRefused(reason) => write!(f, "VPN transport refused: {reason}"),
            Self::RouteConfigUnsupported(reason) => {
                write!(f, "platform route config unsupported: {reason}")
            }
        }
    }
}

impl core::error::Error for VpnError {}
