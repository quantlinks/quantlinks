//! Errors for sans-io transport session operations.

use core::fmt;

/// Error returned by `net-transport-proto`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The envelope cannot perform this transport operation (for example E0 QUIC).
    EnvelopeNotAllowed(&'static str),
    /// No handshake is permitted on this envelope (E0).
    NoHandshakeAtE0,
    /// Version negotiation failed or a peer is below the floor.
    VersionMismatch,
    /// The cryptographic suite is below the policy floor or not allowed.
    SuiteFloorRejected,
    /// A requested auth mode is not allowed by policy.
    AuthModeNotAllowed,
    /// Constrained-chain byte cap exceeded.
    ChainCapExceeded,
    /// Handshake or operation requires sufficient time confidence.
    TimeConfidenceInsufficient,
    /// Session is not in a valid phase for the operation.
    InvalidState(&'static str),
    /// Server flight would exceed the anti-amplification budget.
    AntiAmplificationBlocked,
    /// A capability is not bound to this path/session.
    CapabilityNotBound,
    /// Capability binding failed validation.
    CapabilityRejected(&'static str),
    /// 0-RTT is forbidden for this operation or profile.
    ZeroRttForbidden(&'static str),
    /// A 0-RTT nonce was replayed.
    ReplayDetected,
    /// A plane is not allowed by the session config.
    PlaneNotAllowed,
    /// A resumption ticket did not match this peer/version.
    InvalidResumptionTicket,
    /// ALPN or control-frame encoding is malformed.
    InvalidEncoding(&'static str),
    /// noq-proto configuration error.
    InvalidConfig(&'static str),
    /// Configured policy was invalid.
    InvalidPolicy(&'static str),
    /// Path is unknown.
    UnknownPath,
    /// Peer identity failed verification.
    PeerAuthenticationFailed,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EnvelopeNotAllowed(reason) => write!(f, "envelope not allowed: {reason}"),
            Self::NoHandshakeAtE0 => f.write_str("no handshake is permitted at E0"),
            Self::VersionMismatch => f.write_str("protocol version negotiation failed"),
            Self::SuiteFloorRejected => f.write_str("suite below policy floor or not allowed"),
            Self::AuthModeNotAllowed => f.write_str("authentication mode not allowed"),
            Self::ChainCapExceeded => f.write_str("constrained capability chain cap exceeded"),
            Self::TimeConfidenceInsufficient => {
                f.write_str("time confidence insufficient for session policy")
            }
            Self::InvalidState(reason) => write!(f, "invalid session state: {reason}"),
            Self::AntiAmplificationBlocked => {
                f.write_str("server flight exceeds 3x anti-amplification budget")
            }
            Self::CapabilityNotBound => f.write_str("capability is not bound to this path"),
            Self::CapabilityRejected(reason) => write!(f, "capability rejected: {reason}"),
            Self::ZeroRttForbidden(reason) => write!(f, "0-RTT forbidden: {reason}"),
            Self::ReplayDetected => f.write_str("0-RTT nonce replay detected"),
            Self::PlaneNotAllowed => f.write_str("ALPN plane is not allowed by session policy"),
            Self::InvalidResumptionTicket => f.write_str("invalid resumption ticket"),
            Self::InvalidEncoding(reason) => write!(f, "invalid encoding: {reason}"),
            Self::InvalidConfig(reason) => write!(f, "invalid transport configuration: {reason}"),
            Self::InvalidPolicy(reason) => write!(f, "invalid policy: {reason}"),
            Self::UnknownPath => f.write_str("unknown path id"),
            Self::PeerAuthenticationFailed => f.write_str("peer authentication failed"),
        }
    }
}

impl core::error::Error for TransportError {}
