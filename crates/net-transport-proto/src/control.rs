// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Control-stream frame encoding/decoding and version negotiation.

use net_auth::InvocationBinding;
use net_auth::codec::{Reader, put_bytes, put_u32};

use crate::error::TransportError;

/// Control-stream frame carried once per connection/control plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlFrame {
    /// Advertises supported wire protocol version range.
    VersionOffer {
        /// Minimum version.
        min_version: u32,
        /// Maximum version.
        max_version: u32,
    },
    /// Selects a protocol version bound into the transcript.
    VersionSelect {
        /// Selected version.
        version: u32,
    },
    /// Carries a signed capability invocation binding.
    CapabilityInvocation {
        /// Invocation binding (boxed to keep every control frame variant small).
        binding: Box<InvocationBinding>,
    },
}

impl ControlFrame {
    /// Encodes the frame canonically.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidEncoding`] if invocation encoding fails.
    pub fn encode(&self) -> Result<Vec<u8>, TransportError> {
        let mut out = Vec::new();
        match self {
            Self::VersionOffer {
                min_version,
                max_version,
            } => {
                out.push(1);
                put_u32(&mut out, *min_version);
                put_u32(&mut out, *max_version);
            }
            Self::VersionSelect { version } => {
                out.push(2);
                put_u32(&mut out, *version);
            }
            Self::CapabilityInvocation { binding } => {
                out.push(3);
                let encoded = binding
                    .encode()
                    .map_err(|_| TransportError::InvalidEncoding("invocation encode failed"))?;
                put_bytes(&mut out, &encoded)
                    .map_err(|_| TransportError::InvalidEncoding("invocation too large"))?;
            }
        }
        Ok(out)
    }

    /// Decodes a complete control frame strictly.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, TransportError> {
        let mut reader = Reader::new(bytes);
        let frame = match reader
            .u8()
            .map_err(|_| TransportError::InvalidEncoding("truncated control frame"))?
        {
            1 => {
                let min_version = reader
                    .u32()
                    .map_err(|_| TransportError::InvalidEncoding("truncated version offer"))?;
                let max_version = reader
                    .u32()
                    .map_err(|_| TransportError::InvalidEncoding("truncated version offer"))?;
                Self::VersionOffer {
                    min_version,
                    max_version,
                }
            }
            2 => {
                let version = reader
                    .u32()
                    .map_err(|_| TransportError::InvalidEncoding("truncated version select"))?;
                Self::VersionSelect { version }
            }
            3 => {
                let binding_bytes = reader
                    .bytes()
                    .map_err(|_| TransportError::InvalidEncoding("truncated invocation"))?;
                let binding = InvocationBinding::decode(&binding_bytes)
                    .map_err(|_| TransportError::InvalidEncoding("invalid invocation binding"))?;
                Self::CapabilityInvocation {
                    binding: Box::new(binding),
                }
            }
            _ => return Err(TransportError::InvalidEncoding("unknown control frame tag")),
        };
        reader
            .finish()
            .map_err(|_| TransportError::InvalidEncoding("trailing control bytes"))?;
        Ok(frame)
    }
}

/// Negotiates the highest overlapping protocol version within policy bounds.
///
/// # Errors
///
/// Returns [`TransportError::VersionMismatch`] when no version overlaps or
/// [`TransportError::InvalidPolicy`] for inverted policy bounds.
pub const fn negotiate_versions(
    policy_min: u32,
    policy_max: u32,
    peer_min: u32,
    peer_max: u32,
) -> Result<u32, TransportError> {
    if policy_min == 0 || policy_min > policy_max {
        return Err(TransportError::InvalidPolicy(
            "invalid local version bounds",
        ));
    }
    if peer_min > peer_max {
        return Err(TransportError::VersionMismatch);
    }
    let low = if policy_min > peer_min {
        policy_min
    } else {
        peer_min
    };
    let high = if policy_max < peer_max {
        policy_max
    } else {
        peer_max
    };
    if low > high {
        Err(TransportError::VersionMismatch)
    } else {
        Ok(high)
    }
}
