// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Mesh wire and routing errors.

use core::fmt;

/// Mesh packet, path-table, or forwarding error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshError {
    /// Wire bytes were truncated, malformed, or had trailing data.
    InvalidEncoding(&'static str),
    /// A packet, advertisement, or field exceeded a hard bound.
    LimitExceeded(&'static str),
    /// A path table was configured with an invalid capacity.
    InvalidCapacity,
    /// Endpoint identity derivation failed.
    IdentityHashFailed,
}

impl fmt::Display for MeshError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => write!(formatter, "invalid mesh encoding: {reason}"),
            Self::LimitExceeded(field) => write!(formatter, "mesh {field} exceeds limit"),
            Self::InvalidCapacity => write!(formatter, "mesh path table capacity must be non-zero"),
            Self::IdentityHashFailed => write!(formatter, "mesh endpoint identity hash failed"),
        }
    }
}

impl core::error::Error for MeshError {}
