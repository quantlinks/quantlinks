// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for link resilience, FEC, ARQ, and erasure coding.

use core::fmt;

/// Error returned by `net-resilience`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResilienceError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed encoding or state.
    InvalidEncoding(&'static str),
    /// Policy refusal for a link/path.
    PolicyRejected(&'static str),
    /// FEC hook failure.
    Fec(&'static str),
    /// NACK/ARQ state failure.
    Arq(&'static str),
    /// Erasure transfer could not reconstruct the object.
    Erasure(&'static str),
    /// Make-before-break path change error.
    PathChange(&'static str),
    /// Simulator assertion failed.
    SimulatorAssertion(&'static str),
}

impl fmt::Display for ResilienceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid resilience config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid resilience encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "resilience policy rejected: {reason}"),
            Self::Fec(reason) => write!(f, "FEC error: {reason}"),
            Self::Arq(reason) => write!(f, "ARQ error: {reason}"),
            Self::Erasure(reason) => write!(f, "erasure coding error: {reason}"),
            Self::PathChange(reason) => write!(f, "path change error: {reason}"),
            Self::SimulatorAssertion(reason) => {
                write!(f, "resilience simulator assertion: {reason}")
            }
        }
    }
}

impl core::error::Error for ResilienceError {}
